"""Offline process tests: python scripts/test_daily.py --binary PATH.

Uses a signed historical beacon; never registers OS tasks or submits proofs.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest

from audit_ecdsa import audit

ROOT = Path(__file__).resolve().parents[1]
BINARY = None
DATE = "2026-12-06"
BEACON = ROOT / "fixtures/beacon-2026-12-06.json"


class DailyProcessTests(unittest.TestCase):
    def test_archived_signed_field_log_daily_proof(self):
        directory = ROOT / 'docs/validation-daily-field-logs-2026-12-15'
        result = json.loads((directory / 'result.json').read_text(encoding='utf-8'))
        proof_path = directory / result['proof']
        proof_bytes = proof_path.read_bytes()
        self.assertEqual(hashlib.sha256(proof_bytes).hexdigest(), result['proof_sha256'])
        proof = json.loads(proof_bytes)
        self.assertEqual(proof['curve_id'], result['curve'])
        self.assertEqual(proof['handle'], result['handle'])
        self.assertEqual(proof['beacon']['round'], result['round'])
        self.assertEqual(proof['compute_ms'], result['outcome']['proof_compute_ms'])
        self.assertFalse(result['submitted'])
        self.assertEqual(result['outcome']['repeat_run_attempts'], 1)
        self.call('verify', proof_path)
        audit(proof)

    def test_v416_native_routes_checkpoint_real_work_and_ss512_mov_resumes(self):
        routes = [(curve, 'native') for curve in
                  ('mnt6-124', 'bls12-184', 'ss-512', 'mnt4-298', 'bls12-256', 'bls24-509')]
        routes.append(('ss-512', 'mov'))
        for curve, backend in routes:
            checkpoint = self.root / (curve+'-'+backend+'.json')
            output = self.root / (curve+'-'+backend+'-proof.json')
            args = ['solve', '--curve', curve, '--backend', backend, '--handle', 'daily_test',
                    '--date', DATE, '--beacon', BEACON, '--checkpoint', checkpoint,
                    '--out', output, '--max-seconds', '3', '--threads', '1',
                    '--dp-bits', '10', '--max-points', '10000']
            previous = 0
            for _ in range(2 if curve == 'ss-512' else 1):
                self.call(*args, ok=False)
                self.assertFalse(output.exists())
                state = json.loads(checkpoint.read_text(encoding='utf-8'))['snapshot']
                self.assertEqual(state['curve'], curve)
                self.assertEqual(state['representation'],
                                 'tate-fp2' if backend == 'mov' else 'weierstrass')
                self.assertGreater(state['ops'], previous, f'{curve} {backend} did not advance')
                previous = state['ops']

    def test_added_curve_searches_resume_native_and_supersingular_mov_checkpoints(self):
        routes = [(c, 'native') for c in ('eccp-109', 'ss-192', 'ss-256', 'mnt4-126', 'bn-96')]
        routes += [(c, 'mov') for c in ('ss-192', 'ss-256')]
        for curve, backend in routes:
            checkpoint = self.root / (curve+'-'+backend+'.json')
            output = self.root / (curve+'-'+backend+'-proof.json')
            args = ['solve', '--curve', curve, '--backend', backend, '--handle', 'daily_test',
                    '--date', DATE, '--beacon', BEACON, '--checkpoint', checkpoint,
                    '--out', output, '--max-seconds', '1', '--threads', '1',
                    '--dp-bits', '10', '--max-points', '10000']
            previous = 0
            for _ in range(2):
                self.call(*args, ok=False)
                self.assertFalse(output.exists())
                state = json.loads(checkpoint.read_text(encoding='utf-8'))['snapshot']
                self.assertEqual(state['curve'], curve)
                self.assertEqual(state['representation'], 'tate-fp2' if backend == 'mov' else 'weierstrass')
                self.assertGreater(state['ops'], previous, f'{curve} {backend} did not advance its checkpoint')
                previous = state['ops']

    def test_all_current_curves_can_be_configured_and_new_mov_routes_are_validated(self):
        catalog = json.loads(self.call('curves').stdout)
        self.assertEqual(len(catalog), 47)
        char3 = {row['curve']: row for row in catalog if row['curve'].startswith('char3-')}
        self.assertEqual(set(char3), {'char3-97', 'char3-163'})
        for row in char3.values():
            self.assertEqual(row['backend'], 'generic-char3-rho-v1')
            self.assertFalse(row['native_supported'])
            self.assertFalse(row['cuda_supported'])
        bn96 = next(row for row in catalog if row['curve'] == 'bn-96')
        self.assertTrue(bn96['native_supported'])
        self.assertEqual(bn96['endomorphism_orbit_size'], 6)
        self.assertEqual(bn96['backend'], 'native-montgomery-rho-v1')
        self.assertFalse(bn96['crandall_supported'])
        self.assertTrue(bn96['cuda_supported'])
        self.assertFalse(bn96['mov_supported'])
        self.assertEqual({row['curve'] for row in catalog if row['cuda_supported']},
                         {'ecdlp-36','ecdlp-52','ecdlp-64','ecdlp-80','ecdlp-96',
                          'ss-36','ss-52','ss-68','bn-96'})
        gpu_profile = self.root / 'bn96-gpu.json'
        self.call('daily', 'init', '--handle', 'daily_test', '--curves', 'bn-96',
                  '--backend', 'cuda', '--out', gpu_profile)
        profile = json.loads(gpu_profile.read_text())
        self.assertEqual(profile['curves'], ['bn-96'])
        self.assertEqual(profile['backend'], 'cuda')
        self.assertFalse(profile['submit'])
        self.assertNotIn('curve_backends', profile)
        mixed_gpu_profile = self.root / 'mixed-gpu.json'
        self.call('daily', 'init', '--handle', 'daily_test', '--curves',
                  'ecdlp-36,ss-36,ecdlp-52', '--backend', 'cuda', '--out', mixed_gpu_profile)
        mixed = json.loads(mixed_gpu_profile.read_text())
        self.assertEqual(mixed['curve_backends'],
                         {'ecdlp-36': 'auto', 'ss-36': 'auto'})
        self.assertEqual(mixed['backend'], 'cuda')
        ss68_gpu_profile = self.root / 'ss68-gpu.json'
        self.call('daily', 'init', '--handle', 'daily_test', '--curves', 'ss-68',
                  '--backend', 'cuda', '--out', ss68_gpu_profile)
        self.assertEqual(json.loads(ss68_gpu_profile.read_text())['curves'], ['ss-68'])
        added = {'eccp-109', 'ss-192', 'ss-256', 'mnt4-126', 'curve125', 'eccp-131',
                 'secp144k1', 'brainpoolp256r1', 'p521', 'ed448', 'fourq',
                 'ss-320', 'ss-384', 'cp3-240', 'mnt6-159', 'bn-96',
                 'mnt6-124', 'bls12-184', 'ss-512', 'mnt4-298', 'bls12-256', 'bls24-509',
                 'ss-68', 'ss-224', 'ss-512-trapdoor', 'rfc6509', 'bn-160'}
        self.assertTrue(added <= {row['curve'] for row in catalog})
        self.init(','.join(row['curve'] for row in catalog))
        self.assertEqual(len(self.status()['jobs']), 47)
        for curve in ('ss-68', 'ss-192', 'ss-224', 'ss-256', 'ss-320', 'ss-384', 'ss-512', 'ss-512-trapdoor', 'mnt4-126'):
            output = self.root / (curve+'.json')
            self.call('daily', 'init', '--handle', 'daily_test', '--curves', curve,
                      '--backend', 'mov', '--out', output, ok=curve != 'mnt4-126')
        for row in catalog:
            if row['curve'] in added:
                self.assertEqual(row['native_supported'], row['curve'] not in {'bn-160', 'fourq', 'rfc6509'})
                self.assertEqual(row['cuda_supported'], row['curve'] in ('bn-96', 'ss-68'))
                self.assertEqual(row['mov_supported'], row['curve'] in ('ss-68', 'ss-192', 'ss-224', 'ss-256', 'ss-320', 'ss-384', 'ss-512', 'ss-512-trapdoor'))
                self.assertEqual(row['endomorphism_orbit_size'], 6 if row['curve'] in ('secp144k1', 'bn-96', 'bls12-184', 'bls12-256', 'bls24-509')
                                 else 1 if row['curve'] in ('bn-160', 'fourq', 'rfc6509') else 2)
                if row['curve'] == 'ed448':
                    self.assertEqual(row['backend'], 'native-montgomery-rho-v1')
                    self.call('daily', 'init', '--handle', 'daily_test', '--curves', row['curve'],
                              '--backend', 'native', '--out', self.root/(row['curve']+'-native.json'))
                if row['curve'] in ('bn-160', 'fourq', 'rfc6509'):
                    self.assertEqual(row['backend'], 'generic-rho')
                    self.call('daily', 'init', '--handle', 'daily_test', '--curves', row['curve'],
                              '--backend', 'native', '--out', self.root/(row['curve']+'-native.json'), ok=False)

    def test_short_executable_name_in_help_and_version(self):
        self.assertTrue(self.call("--version").stdout.startswith("ecdlp "))
        self.assertIn("Usage: ecdlp", self.call("--help").stdout)

    def test_per_curve_cpu_backends_launch_distinct_checkpoint_engines(self):
        self.init('ss-128,ss-192', seconds=1)
        config = json.loads(self.config.read_text(encoding='utf-8'))
        config['curve_backends'] = {'ss-128': 'mov', 'ss-192': 'native'}
        config['dp_bits'] = 10
        config['max_points'] = 10000
        self.config.write_text(json.dumps(config), encoding='utf-8')
        self.assertEqual([job['method'] for job in self.status()['jobs']], ['mov', 'native'])
        self.call(*self.run_args(), ok=False)
        state = self.status()
        self.assertEqual([job['attempts'] for job in state['jobs']], [1, 1])
        directory = self.root / 'daily-state' / 'daily_test' / DATE
        for curve, backend, representation in (
            ('ss-128', 'mov', 'tate-fp2'),
            ('ss-192', 'native', 'weierstrass'),
        ):
            checkpoint = directory / f'{curve}-{backend}-Endomorphism.checkpoint'
            snapshot = json.loads(checkpoint.read_text(encoding='utf-8'))['snapshot']
            self.assertEqual(snapshot['curve'], curve)
            self.assertEqual(snapshot['representation'], representation)
            self.assertGreater(snapshot['ops'], 0)

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="ecdlp daily ' literal ")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.config = self.root / "daily config.json"

    def call(self, *args, ok=True):
        result = subprocess.run([str(BINARY), *map(str, args)], capture_output=True,
                                text=True, encoding="utf-8", timeout=90)
        if ok:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        return result

    def init(self, curves, backend="auto", seconds=30):
        self.call("daily", "init", "--handle", "daily_test", "--curves", curves,
                  "--backend", backend, "--threads", 2, "--max-seconds", seconds,
                  "--out", self.config)
        self.assertFalse(json.loads(self.config.read_text(encoding="utf-8"))["submit"])

    def run_args(self):
        return ["daily", "run", "--once", "--date", DATE, "--beacon", str(BEACON),
                "--config", str(self.config)]

    def status(self):
        return json.loads(self.call("daily", "status", "--config", self.config,
                                    "--date", DATE).stdout)

    def wait_for(self, predicate, seconds=60):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            value = predicate()
            if value:
                return value
            time.sleep(0.1)
        self.fail("condition did not become true before the deadline")

    def test_crandall_daily_route_solves_actual_targets_and_rejects_unsupported_curves(self):
        self.call('daily','init','--handle','daily_test','--curves','ss-128',
                  '--backend','crandall','--out',self.root/'invalid.json',ok=False)
        self.assertFalse((self.root/'invalid.json').exists())
        self.init('ecdlp-36,ss-36','crandall')
        self.call(*self.run_args())
        self.assertTrue(all(j['status']=='solved' for j in self.status()['jobs']))
        proofs=list((self.root/'daily-state/daily_test'/DATE).glob('*-daily_test.json'))
        self.assertEqual(len(proofs),2)
        for path in proofs:
            self.call('verify',path)
            proof=json.loads(path.read_text(encoding='utf-8'))
            audit(proof)
            self.assertIn('+native-crandall-rho-v1+',proof['engine_revision'])

    def test_seeded_daily_configuration_is_limited_to_word_curves(self):
        valid = self.root / 'seeded.json'
        self.call('daily', 'init', '--handle', 'daily_test', '--curves', 'ecdlp-80,ecdlp-96',
                  '--backend', 'word-seeded', '--out', valid)
        config = json.loads(valid.read_text(encoding='utf-8'))
        self.assertEqual(config['backend'], 'word-seeded')
        invalid = self.root / 'invalid-seeded.json'
        self.call('daily', 'init', '--handle', 'daily_test', '--curves', 'ss-36',
                  '--backend', 'word-seeded', '--out', invalid, ok=False)
        self.assertFalse(invalid.exists())

    def test_complete_offline_run_and_reuse_immutable_proofs(self):
        self.init("ecdlp-36,ss-36")
        self.call(*self.run_args())
        status = self.status()
        self.assertTrue(all(j["status"] == "solved" and j["attempts"] == 1
                            and not j["process_lock_held"] for j in status["jobs"]))
        proofs = list((self.root / "daily-state/daily_test" / DATE).glob("*-daily_test.json"))
        self.assertEqual(len(proofs), 2)
        original = {p: p.read_bytes() for p in proofs}
        for path in proofs:
            self.call("verify", path)
            audit(json.loads(path.read_text(encoding="utf-8")))
        self.call(*self.run_args())
        self.call("daily", "retry", "--config", self.config, "--date", DATE)
        self.assertEqual(original, {p: p.read_bytes() for p in proofs})
        self.assertTrue(all(j["attempts"] == 1 for j in self.status()["jobs"]))

    def test_alternate_date_order_runs_signed_targets_and_survives_replay(self):
        self.init("ecdlp-36,ss-36")
        config = json.loads(self.config.read_text(encoding="utf-8"))
        config["alternate_curves"] = ["ss-36", "ecdlp-36"]
        self.config.write_text(json.dumps(config), encoding="utf-8")
        self.assertEqual(self.status()["attempt_order"], ["ss-36", "ecdlp-36"])

        first = self.call(*self.run_args())
        self.assertLess(first.stderr.index(f"Daily {DATE}: ss-36,"),
                        first.stderr.index(f"Daily {DATE}: ecdlp-36,"))
        proofs = sorted((self.root / "daily-state/daily_test" / DATE).glob("*-daily_test.json"))
        self.assertEqual(len(proofs), 2)
        original = {path: path.read_bytes() for path in proofs}
        for path in proofs:
            self.call("verify", path)
            audit(json.loads(path.read_text(encoding="utf-8")))

        self.call(*self.run_args())
        self.assertEqual(original, {path: path.read_bytes() for path in proofs})
        self.assertTrue(all(job["attempts"] == 1 for job in self.status()["jobs"]))

    def test_curve_budget_is_reported_and_exhaustion_survives_restart(self):
        self.init("p256", "native", seconds=10)
        config = json.loads(self.config.read_text(encoding="utf-8"))
        config["curve_max_seconds"] = {"p256": 1}
        self.config.write_text(json.dumps(config), encoding="utf-8")
        self.call(*self.run_args(), ok=False)
        job = self.status()["jobs"][0]
        self.assertEqual(job["budget_seconds"], 1)
        self.assertEqual(job["attempts"], 1)
        self.assertGreater(job["budget_used_ms"], 0)
        self.call(*self.run_args(), ok=False)
        job = self.status()["jobs"][0]
        self.assertEqual(job["attempts"], 1)
        self.assertEqual(job["status"], "stopped")

    def test_abandoned_short_attempt_refunds_unused_reservation_and_solves(self):
        self.init("ecdlp-36", seconds=10)
        initial = self.status()
        job = {key: initial["jobs"][0][key] for key in
               ("curve", "status", "budget_used_ms", "attempts", "process_id", "error", "receipt")}
        job.update(status="running", budget_used_ms=10000, attempts=1,
                   process_id=999999, attempt_reserved_ms=10000,
                   attempt_started_unix_ms=int(time.time() * 1000) - 2000)
        state = {key: initial[key] for key in
                 ("schema", "date", "round", "handle", "updated_utc")}
        state["jobs"] = [job]
        state_path = self.root / "daily-state" / "daily_test" / DATE / "status.json"
        state_path.parent.mkdir(parents=True, exist_ok=True)
        state_path.write_text(json.dumps(state), encoding="utf-8")

        self.call(*self.run_args())
        final = self.status()["jobs"][0]
        self.assertEqual(final["status"], "solved")
        self.assertEqual(final["attempts"], 2)
        self.assertLess(final["budget_used_ms"], 10000)
        self.assertNotIn("attempt_reserved_ms", final)
        proof = next(state_path.parent.glob("ecdlp-36-*-daily_test.json"))
        self.call("verify", proof)
        audit(json.loads(proof.read_text(encoding="utf-8")))

    def test_parent_crash_does_not_duplicate_a_live_worker_or_restore_budget(self):
        self.init("p256", "native", seconds=10)
        # These log handles and the Popen belong exclusively to this test.
        with (self.root / "parent.log").open("wb") as log:
            parent = subprocess.Popen([str(BINARY), *self.run_args()],
                                      stdin=subprocess.DEVNULL, stdout=log, stderr=log)
            try:
                def live_job():
                    job = self.status()["jobs"][0]
                    return job if job["process_id"] and job["process_lock_held"] else None
                job = self.wait_for(live_job)
                self.assertEqual(job["attempts"], 1)
                self.assertEqual(job["budget_used_ms"], 10000)
                duplicate = self.call(*self.run_args(), ok=False)
                self.assertIn("another process owns", duplicate.stderr)
                parent.kill()
                parent.wait(timeout=10)
                # A hard parent crash can leave its child alive. Its OS lock,
                # rather than a stale PID, prevents a second mathematical search.
                self.assertTrue(self.status()["jobs"][0]["process_lock_held"])
                self.call(*self.run_args(), ok=False)
                current = self.status()["jobs"][0]
                self.assertEqual(current["attempts"], 1)
                self.assertEqual(current["process_id"], job["process_id"])
                self.assertEqual(current["budget_used_ms"], 10000)
            finally:
                if parent.poll() is None:
                    parent.kill()
                    parent.wait(timeout=10)
                # Wait on the precise proof lock observed above. Never kill an
                # unrelated PID, and never infer termination from a timeout.
                self.wait_for(lambda: not self.status()["jobs"][0]["process_lock_held"])
        self.call(*self.run_args(), ok=False)
        final = self.status()["jobs"][0]
        self.assertEqual(final["status"], "stopped")
        self.assertIsNone(final["process_id"])
        self.assertEqual(final["attempts"], 1)
        self.assertEqual(final["budget_used_ms"], 10000)

    def test_scheduler_generation_is_inert_and_preserves_paths(self):
        self.init("ecdlp-36")
        for platform, suffix in (("windows", ".ps1"), ("linux", ".service"), ("macos", ".plist")):
            out = self.root / platform
            self.call("daily", "schedule", "--config", self.config,
                      "--out-dir", out, "--platform", platform)
            files = list(out.glob("*" + suffix))
            self.assertEqual(len(files), 1)
            self.call("daily", "schedule", "--config", self.config,
                      "--out-dir", out, "--platform", platform, ok=False)
            if platform == "windows" and os.name == "nt":
                # Parse the generated PowerShell without executing its contents.
                script = ("$tokens=$null; $errors=$null; "
                          "[System.Management.Automation.Language.Parser]::ParseFile("
                          "'" + str(files[0]).replace("'", "''") + "', [ref]$tokens, [ref]$errors) | Out-Null; "
                          "if ($errors.Count) { $errors | Out-String | Write-Error; exit 1 }")
                # Hosted Windows runners can spend over 30 seconds starting
                # Windows PowerShell/.NET. Keep syntax validation bounded,
                # without executing the generated scheduler or retrying it.
                result = subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive",
                                         "-Command", script], capture_output=True, text=True, timeout=90,
                                        creationflags=subprocess.CREATE_NO_WINDOW)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            if platform == "macos":
                import plistlib
                plist = plistlib.loads(files[0].read_bytes())
                self.assertEqual(Path(plist["ProgramArguments"][-1]), self.config.resolve())
            if platform == "linux" and os.name == "posix":
                import shutil
                if shutil.which("systemd-analyze"):
                    result = subprocess.run(["systemd-analyze", "verify", str(files[0])],
                                            capture_output=True, text=True, timeout=30)
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse((self.root / "daily-state").exists())

    def test_cluster_preparation_and_durable_replay_without_network_workers(self):
        import struct
        directory = self.root / "cluster job"
        self.call("cluster", "prepare", "--curve", "ecdlp-36", "--handle", "daily_test",
                  "--date", DATE, "--beacon", BEACON, "--dp-bits", 8,
                  "--directory", directory)
        manifest = json.loads((directory / "job.json").read_text(encoding="utf-8"))
        journal = directory / "points.log"
        self.assertEqual(journal.stat().st_size, 40)
        payload = (bytes.fromhex(manifest["job_id"]) + bytes([1])*16
                   + struct.pack("<QQI", 1, 8192, 0))
        batch = self.root / "batch.bin"
        batch.write_bytes(bytes([0])*32 + payload[32:])
        result = self.call("cluster", "ingest", "--directory", directory, "--batch", batch, ok=False)
        self.assertIn("different cluster job", result.stderr)
        self.assertEqual(journal.stat().st_size, 40)
        batch.write_bytes(payload)
        self.call("cluster", "ingest", "--directory", directory, "--batch", batch)
        original = journal.read_bytes()
        replay = self.call("cluster", "ingest", "--directory", directory, "--batch", batch)
        self.assertTrue(json.loads(replay.stdout.splitlines()[0])["replayed"])
        self.assertEqual(journal.read_bytes(), original)
        status = json.loads(self.call("cluster", "status", "--directory", directory).stdout)
        self.assertEqual(status["reported_operations"], 8192)
        self.assertEqual(status["workers"], 1)
        self.assertTrue(status["network_workers_available"])
        self.assertFalse((directory / "proof.json").exists())
        with journal.open("ab") as stream:
            stream.write(b"\x01")
        self.call("cluster", "status", "--directory", directory)
        self.assertEqual(journal.read_bytes(), original)
        manifest["job"]["public_key"] = "00"
        (directory / "job.json").write_text(json.dumps(manifest), encoding="utf-8")
        self.call("cluster", "status", "--directory", directory, ok=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args, rest = parser.parse_known_args()
    BINARY = args.binary.resolve(strict=True)
    unittest.main(argv=[__file__, *rest])
