"""Guard real-challenge benchmark evidence and publishing; never submits."""
import argparse
import copy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import re
import statistics
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace

import benchmark_cpu as bench
import update_leaderboard_records as leaderboard

BINARY=None
FIXTURE=bench.ROOT/'fixtures/benchmark-proof-2026-12-08-ecdlp36.json'


class LeaderboardUpdateTests(unittest.TestCase):
    def setUp(self):
        self.snapshot_path = sorted(leaderboard.SNAPSHOTS.glob('leaderboard-20??-??-??.json'))[-1]
        self.snapshot = leaderboard.load_snapshot(self.snapshot_path)
        self.docs = (bench.ROOT / 'docs/benchmarks.md').read_text(encoding='utf-8')
        self.readme = (bench.ROOT / 'README.md').read_text(encoding='utf-8')

    def test_current_snapshot_refresh_preserves_all_curated_benchmarks(self):
        self.assertEqual(leaderboard.update_catalog(self.docs, self.snapshot,
                                                     self.snapshot_path.name), self.docs)
        self.assertEqual(leaderboard.update_headline(self.readme, self.snapshot), self.readme)

    def test_new_site_record_changes_only_leaderboard_sections(self):
        snapshot = copy.deepcopy(self.snapshot)
        next(row for row in snapshot['curves'] if row['id'] == 'ecdlp-36')['record'] = {
            'proof_id': 999999, 'handle': 'example', 'solve_ms': 123,
            'utc_date': '2026-12-17',
        }
        docs = leaderboard.update_catalog(self.docs, snapshot, self.snapshot_path.name)
        readme = leaderboard.update_headline(self.readme, snapshot)
        self.assertIn('[0.123 s](https://ecdlp.live/proof/999999) · example', docs)
        self.assertIn('[0.123 s](https://ecdlp.live/proof/999999) · example', readme)
        self.assertEqual(docs.split('## All ', 1)[0], self.docs.split('## All ', 1)[0])
        self.assertEqual(docs.split('## Reading and updating this record\n', 1)[1],
                         self.docs.split('## Reading and updating this record\n', 1)[1])
        self.assertEqual(readme.split('## What are we trying to solve?\n', 1)[1],
                         self.readme.split('## What are we trying to solve?\n', 1)[1])
        self.assertIn('ss128-gram-incremental-2026-12-17', readme)

    def test_missing_benchmark_boundary_fails_closed(self):
        with self.assertRaises(ValueError):
            leaderboard.update_headline(self.readme.replace('## Current benchmarks\n', ''),
                                        self.snapshot)

    def test_new_catalog_curve_gets_record_row_without_inventing_a_solve(self):
        snapshot = copy.deepcopy(self.snapshot)
        snapshot['curves'].append({
            'id': 'ecdlp-test-new', 'track': 'prime',
            'effective_security_bits': 48, 'auxiliary': True, 'record': None,
        })
        docs = leaderboard.update_catalog(self.docs, snapshot, self.snapshot_path.name)
        self.assertIn(f'## All {len(snapshot["curves"])} daily curves', docs)
        self.assertIn('| `ecdlp-test-new` (aux) | 48 | — | — |', docs)
        self.assertIn('ss128-gram-incremental-2026-12-17', docs)


class BenchmarkTests(unittest.TestCase):
    def test_bn96_cubic_orbit_is_an_accepted_original_signed_solve(self):
        root = bench.ROOT / 'docs/benchmarks/bn96-2026-12-17'
        report = json.loads((root / 'audited-result.json').read_text(encoding='utf-8'))
        proof_bytes = (root / report['proof']).read_bytes()
        receipt_bytes = (root / report['site_receipt']).read_bytes()
        self.assertEqual(hashlib.sha256(proof_bytes).hexdigest(), report['proof_sha256'])
        self.assertEqual(hashlib.sha256(receipt_bytes).hexdigest(),
                         report['site_receipt_sha256'])
        proof, receipt = json.loads(proof_bytes), json.loads(receipt_bytes)
        submission = receipt['submission']
        self.assertEqual((report['curve'], report['date_utc'], report['round']),
                         ('bn-96', '2026-12-17', 34887412))
        self.assertEqual((proof['curve_id'], proof['beacon']['round'], proof['handle']),
                         ('bn-96', report['round'], 'jgajek'))
        self.assertEqual((proof['compute_ms'], proof['total_ops'], proof['threads']),
                         (report['proof_compute_ms'], report['total_ops'],
                          report['gpu_threads']))
        self.assertEqual((submission['curveId'], submission['round'],
                          submission['handle'], submission['publicKeyHex'],
                          submission['signatureHex'], submission['computeMs']),
                         (proof['curve_id'], proof['beacon']['round'], proof['handle'],
                          proof['public_key_compressed'], proof['signature_hex'],
                          proof['compute_ms']))
        self.assertEqual((submission['id'], submission['solveMs']),
                         (report['site_proof_id'], report['site_solve_ms']))
        self.assertTrue(receipt['ok'] and report['site_accepted'])
        self.assertFalse(receipt['isAllTimeRecord'])
        self.assertGreater(submission['solveMs'], proof['compute_ms'])
        proof_path = root / report['proof']
        independent = subprocess.run(
            [sys.executable, str(bench.ROOT / 'scripts/audit_ecdsa.py'),
             str(proof_path)], capture_output=True, text=True, timeout=15)
        self.assertEqual(independent.returncode, 0,
                         independent.stdout + independent.stderr)
        if BINARY is not None:
            native = subprocess.run([str(BINARY), 'verify', str(proof_path)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(native.returncode, 0, native.stdout + native.stderr)

    def test_ss128_fresh_target_comparison_uses_two_independent_signed_solves(self):
        import render_workstation_benchmarks as render

        report = render.ss128_fresh_result()
        self.assertEqual([row['threads'] for row in report['results']], [16, 20])
        self.assertTrue(all(row['smooth_lift_trials'][1] > 0 for row in report['results']))
        for row in report['results']:
            if BINARY is not None:
                proof = render.SS128_FRESH.parent / row['proof']
                native = subprocess.run([str(BINARY), 'verify', str(proof)],
                                        capture_output=True, text=True, timeout=15)
                self.assertEqual(native.returncode, 0, native.stdout + native.stderr)

    def test_submitted_ss128_nfs_benchmarks_are_signed_curve_solves(self):
        for date in ('2026-12-14', '2026-12-15'):
            with self.subTest(date=date):
                root = bench.ROOT / f'docs/benchmarks/ss128-nfs-{date}'
                report = json.loads((root / 'audited-result.json').read_text(encoding='utf-8'))
                receipt_path = root / report['site_receipt']
                receipt_bytes = receipt_path.read_bytes()
                receipt = json.loads(receipt_bytes)
                if 'site_receipt_sha256' in report:
                    self.assertEqual(hashlib.sha256(receipt_bytes).hexdigest(),
                                     report['site_receipt_sha256'])
                proof_path = root / report['proof']
                proof_bytes = proof_path.read_bytes()
                proof = json.loads(proof_bytes)
                submission = receipt['submission']
                self.assertEqual(report['date_utc'], date)
                self.assertEqual(hashlib.sha256(proof_bytes).hexdigest(), report['proof_sha256'])
                self.assertEqual((proof['curve_id'], proof['beacon']['round'], proof['compute_ms']),
                                 (report['curve'], report['round'], report['proof_compute_ms']))
                self.assertEqual((submission['curveId'], submission['round'], submission['computeMs']),
                                 (report['curve'], report['round'], report['proof_compute_ms']))
                self.assertEqual((submission['publicKeyHex'], submission['signatureHex']),
                                 (proof['public_key_compressed'], proof['signature_hex']))
                self.assertTrue(receipt['ok'] and report['site_accepted'])
                self.assertEqual(submission['id'], report['site_proof_id'])
                self.assertEqual(submission['solveMs'], report['site_solve_ms'])
                self.assertGreater(report['site_solve_ms'], report['proof_compute_ms'])
                independent = subprocess.run(
                    [sys.executable, str(bench.ROOT / 'scripts/audit_ecdsa.py'), str(proof_path)],
                    capture_output=True, text=True, timeout=15)
                self.assertEqual(independent.returncode, 0, independent.stdout + independent.stderr)
                if BINARY is not None:
                    native = subprocess.run([str(BINARY), 'verify', str(proof_path)],
                                            capture_output=True, text=True, timeout=15)
                    self.assertEqual(native.returncode, 0, native.stdout + native.stderr)

    def test_ss68_table29_uses_complete_signed_proofs(self):
        import render_workstation_benchmarks as render

        baseline = json.loads((bench.ROOT / 'docs/benchmarks/ss68-thread-sweep-2026-12-13/results.json').read_text(encoding='utf-8'))
        variant = next(v for v in baseline['variants'] if v['gpu_threads'] == 65536)
        report = render.ss68_table29(variant, baseline['binary_sha256'])
        self.assertEqual(report['gpu_threads'], 65536)
        self.assertEqual(report['table_bits'], 29)
        self.assertEqual({row['date'] for row in report['solves']},
                         {'2026-12-06', '2026-12-07', '2026-12-08', '2026-12-09',
                          '2026-12-10', '2026-12-11', '2026-12-13'})
        self.assertEqual(report['median_online_ms'], 31.812)
        self.assertEqual(report['slowest_online_ms'], 50.0009)
        for row in report['solves']:
            path = render.SS68_TABLE29.parent / row['proof']
            proof = json.loads(path.read_text(encoding='utf-8'))
            self.assertEqual(proof['beacon']['round'], row['round'])
            self.assertFalse(row['submitted'])
            if BINARY is not None:
                native = subprocess.run([str(BINARY), 'verify', str(path)],
                                        capture_output=True, text=True, timeout=15)
                self.assertEqual(native.returncode, 0, native.stdout + native.stderr)

    def test_ss68_thread_sweep_uses_complete_signed_proofs(self):
        root = bench.ROOT / 'docs/benchmarks/ss68-thread-sweep-2026-12-13'
        report = json.loads((root / 'results.json').read_text(encoding='utf-8'))
        self.assertEqual(report['schema'], 'ecdlp-participant/ss68-precomp-thread-sweep/v1')
        self.assertEqual({v['gpu_threads'] for v in report['variants']}, {65536, 131072})
        self.assertEqual(report['baseline_32768']['source'], '../ss68-precomp-tuning-2026-12-13/tuning.json')
        dates = {'2026-12-06', '2026-12-07', '2026-12-08', '2026-12-09',
                 '2026-12-10', '2026-12-11', '2026-12-13'}
        signatures = {}
        for variant in report['variants']:
            self.assertEqual(variant['table_bits'], 28)
            self.assertEqual(variant['dp_bits'], 8)
            self.assertEqual({row['date'] for row in variant['solves']}, dates)
            run_path = (root / variant['process_record']).resolve(strict=True)
            stdout_path = (root / variant['stdout']).resolve(strict=True)
            self.assertTrue(run_path.is_relative_to(root.resolve()))
            self.assertTrue(stdout_path.is_relative_to(root.resolve()))
            run = json.loads(run_path.read_text(encoding='utf-8-sig'))
            self.assertEqual(run['exit_code'], 0)
            self.assertEqual(run['gpu_threads'], variant['gpu_threads'])
            self.assertEqual(run['executable_sha256'], report['binary_sha256'])
            process_rows = [json.loads(line) for line in stdout_path.read_text(encoding='utf-8').splitlines()]
            self.assertEqual(len(process_rows), 7)
            online_ms = [row['online_complete_seconds'] * 1000 for row in variant['solves']]
            self.assertAlmostEqual(variant['median_online_ms'], statistics.median(online_ms), places=4)
            self.assertAlmostEqual(variant['slowest_online_ms'], max(online_ms), places=4)
            for row, process_row in zip(variant['solves'], process_rows):
                with self.subTest(threads=variant['gpu_threads'], round=row['round']):
                    self.assertEqual(process_row['round'], row['round'])
                    self.assertEqual(process_row['online_complete_seconds'], row['online_complete_seconds'])
                    self.assertEqual(process_row['search_seconds'], row['search_seconds'])
                    self.assertEqual(process_row['preparation_seconds'], variant['public_setup_seconds'])
                    self.assertFalse(process_row['submitted'])
                    path = (root / row['proof']).resolve(strict=True)
                    self.assertTrue(path.is_relative_to(root.resolve()))
                    self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), row['proof_sha256'])
                    proof = json.loads(path.read_text(encoding='utf-8'))
                    self.assertEqual(proof['curve_id'], 'ss-68')
                    self.assertEqual(proof['beacon']['round'], row['round'])
                    self.assertEqual(proof['handle'], 'jgajek')
                    self.assertEqual(proof['threads'], variant['gpu_threads'])
                    self.assertFalse(row['submitted'])
                    midnight = datetime.fromisoformat(row['date'] + 'T00:00:00+00:00')
                    self.assertEqual(row['round'], (int(midnight.timestamp()) - 1692803367 + 2) // 3 + 1)
                    self.assertGreaterEqual(row['online_complete_seconds'] * 1000, proof['compute_ms'])
                    identity = (proof['public_key_compressed'], proof['message'], proof['signature_hex'])
                    self.assertEqual(signatures.setdefault(row['round'], identity), identity)
                    independent = subprocess.run(
                        [sys.executable, str(bench.ROOT / 'scripts/audit_ecdsa.py'), str(path)],
                        capture_output=True, text=True, timeout=15)
                    self.assertEqual(independent.returncode, 0, independent.stdout + independent.stderr)
                    if BINARY is not None:
                        native = subprocess.run([str(BINARY), 'verify', str(path)],
                                                capture_output=True, text=True, timeout=15)
                        self.assertEqual(native.returncode, 0, native.stdout + native.stderr)

    def test_precomputed_table_tuning_uses_real_signed_proofs(self):
        roots = [
            bench.ROOT / 'docs/benchmarks/ss68-precomp-tuning-2026-12-13',
            bench.ROOT / 'docs/benchmarks/ecdlp64-table28-2026-12-13',
        ]
        for root in roots:
            report = json.loads((root / 'tuning.json').read_text(encoding='utf-8'))
            variants = report.get('variants', [report])
            self.assertEqual(len(variants), 2 if 'ss68' in root.name else 1)
            for variant in variants:
                rows = variant['solves']
                self.assertEqual(len(rows), 7)
                self.assertEqual(len({row['round'] for row in rows}), 7)
                online_ms = [row['online_complete_seconds'] * 1000 for row in rows]
                self.assertAlmostEqual(variant['median_online_ms'], statistics.median(online_ms), places=4)
                self.assertAlmostEqual(variant['slowest_online_ms'], max(online_ms), places=4)
                self.assertGreater(variant['preparation_seconds'], 0)
                for row in rows:
                    with self.subTest(root=root.name, bits=variant['table_bits'], round=row['round']):
                        path = (root / row['proof']).resolve(strict=True)
                        self.assertTrue(path.is_relative_to(root.resolve()))
                        self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), row['proof_sha256'])
                        proof = json.loads(path.read_text(encoding='utf-8'))
                        self.assertEqual(proof['beacon']['round'], row['round'])
                        self.assertEqual(proof['curve_id'], 'ss-68' if 'ss68' in root.name else 'ecdlp-64')
                        self.assertEqual(proof['handle'], 'jgajek')
                        midnight = datetime.fromisoformat(row['date'] + 'T00:00:00+00:00')
                        self.assertEqual(row['round'], (int(midnight.timestamp()) - 1692803367 + 2) // 3 + 1)
                        self.assertGreaterEqual(row['online_complete_seconds'] * 1000, proof['compute_ms'])
                        self.assertFalse(row['submitted'])
                        independent = subprocess.run(
                            [sys.executable, str(bench.ROOT / 'scripts/audit_ecdsa.py'), str(path)],
                            capture_output=True, text=True, timeout=15,
                        )
                        self.assertEqual(independent.returncode, 0, independent.stdout + independent.stderr)
                        if BINARY is not None:
                            native = subprocess.run([str(BINARY), 'verify', str(path)],
                                                    capture_output=True, text=True, timeout=15)
                            self.assertEqual(native.returncode, 0, native.stdout + native.stderr)

    def test_prepared_ss68_sprint_is_an_audited_original_signed_solve(self):
        import render_workstation_benchmarks as render
        row = render.ss68_prepared_result()
        self.assertLess(row['online_complete_seconds'], row['public_preparation_seconds'])
        self.assertGreater(row['fresh_process_wall_seconds'], row['public_preparation_seconds'])
        proof = render.SS68_PREPARED.parent / row['proof']
        if BINARY is not None:
            result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_ss68_cpu_native_and_mov_proofs_match_the_submitted_signed_target(self):
        import render_workstation_benchmarks as render
        results = render.ss68_cpu_results()
        self.assertEqual(set(results), {'native', 'mov'})
        for row in results.values():
            self.assertGreater(row['fresh_process_wall_seconds'], row['solver_elapsed_ms'] / 1000)
            proof = render.SS68_CPU.parent / row['proof']
            if BINARY is not None:
                result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                        capture_output=True, text=True, timeout=15)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_submitted_ss68_cuda_solve_matches_exact_process_and_site_receipt(self):
        import render_workstation_benchmarks as render
        row = render.ss68_result()
        self.assertEqual(row['submission_id'], 3251)
        self.assertGreater(row['fresh_process_wall_seconds'], row['solver_elapsed_ms'] / 1000)
        proof = render.SS68.parent / row['proof']
        if BINARY is not None:
            result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_40_bit_cpu_benchmark_is_a_complete_original_signed_solve(self):
        import render_workstation_benchmarks as render
        row = render.cpu80_result()
        self.assertEqual(row['effective_security_bits'], 40)
        self.assertGreater(row['complete_wall_seconds'], 0)
        self.assertGreater(row['search_ops'], 0)
        proof = render.CPU80.parent / row['proof']
        if BINARY is not None:
            result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_submitted_40_bit_cpu_solve_matches_site_receipt(self):
        import render_workstation_benchmarks as render
        row = render.cpu80_seeded_result()
        self.assertEqual(row['backend'], 'word-seeded')
        self.assertEqual(row['submission_id'], 3215)
        proof = render.CPU80_SEEDED.parent / row['proof']
        if BINARY is not None:
            result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_combined_40_bit_cpu_solve_matches_same_signed_target(self):
        import render_workstation_benchmarks as render
        row = render.cpu80_seeded_negation_result()
        seeded = render.cpu80_seeded_result()
        self.assertEqual(row['backend'], 'word-seeded-negation')
        self.assertEqual(row['date'], seeded['date'])
        self.assertEqual(row['round'], seeded['round'])
        self.assertLess(row['proof_compute_ms'], seeded['proof_compute_ms'])
        proof = render.CPU80_SEEDED_NEGATION.parent / row['proof']
        if BINARY is not None:
            result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_matched_word_negation_40_bit_solve_uses_same_signed_target(self):
        import render_workstation_benchmarks as render
        row = render.cpu80_word_negation_matched_result()
        combined = render.cpu80_seeded_negation_result()
        self.assertEqual(row['backend'], 'word-negation')
        self.assertEqual(row['date'], combined['date'])
        self.assertEqual(row['round'], combined['round'])
        self.assertEqual(row['binary_sha256'], combined['binary_sha256'])
        self.assertGreater(row['proof_compute_ms'], 0)
        proof = render.CPU80_WORD_NEGATION_MATCHED.parent / row['proof']
        if BINARY is not None:
            result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_48_bit_cuda_benchmark_is_a_complete_original_signed_solve(self):
        import render_workstation_benchmarks as render
        row = render.cuda96_result()
        self.assertEqual(row['effective_security_bits'], 48)
        self.assertTrue(row['checkpointed'])
        self.assertGreater(row['search_ops'], 0)
        proof = render.CUDA96.parent / row['proof']
        if BINARY is not None:
            result = subprocess.run([str(BINARY), 'verify', str(proof)],
                                    capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_live_record_sprint_archives_original_proofs_without_record_claims(self):
        directory=bench.ROOT/'docs/benchmarks/record-sprint-2026-12-12'
        report=json.loads((directory/'audited-results.json').read_text(encoding='utf-8'))
        self.assertEqual(report['round'],34743412)
        self.assertEqual(report['site_receipts'],0)
        self.assertEqual({row['curve'] for row in report['rows']},
                         {'ecdlp-36','ss-36','ecdlp-52','ss-52','ecdlp-64'})
        for row in report['rows']:
            self.assertEqual(row['status'],'saved-after-record-deadline')
            self.assertFalse(row['submitted'])
            self.assertIsNone(row['site_submission_id'])
            self.assertGreaterEqual(row['local_ready_ms'],row['prior_site_record_ms'])
            proof_path=directory/row['proof']
            self.assertTrue(proof_path.resolve().is_relative_to(directory.resolve()))
            self.assertEqual(bench.sha(proof_path),row['proof_sha256'])
            proof=json.loads(proof_path.read_text(encoding='utf-8-sig'))
            self.assertEqual(proof['curve_id'],row['curve'])
            self.assertEqual(proof['beacon']['round'],report['round'])
            bench.audit(proof)
            if BINARY is not None:
                result=subprocess.run([str(BINARY),'verify',str(proof_path)],capture_output=True,text=True,timeout=15)
                self.assertEqual(result.returncode,0,result.stdout+result.stderr)

    def test_live_sprint_submissions_are_verified_original_proofs(self):
        directory = bench.ROOT / 'docs/benchmarks/record-sprint-2026-12-13'
        report = json.loads((directory / 'audited-results.json').read_text(encoding='utf-8-sig'))
        self.assertEqual(report['round'], 34772212)
        self.assertEqual(report['site_receipts'], 5)
        self.assertEqual({row['curve'] for row in report['rows']},
                         {'ecdlp-36', 'ss-36', 'ecdlp-52', 'ss-52', 'ecdlp-64'})
        self.assertEqual({row['site_submission_id'] for row in report['rows']},
                         set(range(3238, 3243)))
        for row in report['rows']:
            proof_path = directory / row['proof']
            self.assertTrue(proof_path.resolve().is_relative_to(directory.resolve()))
            self.assertEqual(bench.sha(proof_path), row['proof_sha256'])
            proof = json.loads(proof_path.read_text(encoding='utf-8-sig'))
            self.assertEqual(proof['curve_id'], row['curve'])
            self.assertEqual(proof['beacon']['round'], report['round'])
            receipt = row['site_receipt']
            self.assertTrue(receipt['ok'])
            self.assertEqual(receipt['submission']['id'], row['site_submission_id'])
            self.assertEqual(receipt['submission']['signatureHex'], proof['signature_hex'])
            self.assertEqual(receipt['submission']['publicKeyHex'], proof['public_key_compressed'])
            self.assertEqual(receipt['submission']['curveId'], row['curve'])
            self.assertEqual(receipt['submission']['round'], report['round'])
            bench.audit(proof)
            if BINARY is not None:
                result = subprocess.run([str(BINARY), 'verify', str(proof_path)],
                                        capture_output=True, text=True, timeout=15)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_fixed_generator_original_proofs_are_independently_audited_and_native_verified(self):
        import render_workstation_benchmarks as render
        rows=render.precomp_rows()
        self.assertEqual({row['date'] for row in rows},render.DATES)
        for row in rows:
            proof=render.PRECOMP_64.parent/row['proof']
            if BINARY is not None:
                result=subprocess.run([str(BINARY),'verify',str(proof)],capture_output=True,text=True,timeout=15)
                self.assertEqual(result.returncode,0,result.stdout+result.stderr)
        small=render.precomp_small_rows()
        self.assertEqual(len(small),12)
        for row in small:
            proof=render.PRECOMP_SMALL.parent/row['proof']
            if BINARY is not None:
                result=subprocess.run([str(BINARY),'verify',str(proof)],capture_output=True,text=True,timeout=15)
                self.assertEqual(result.returncode,0,result.stdout+result.stderr)

    def test_cuda_l2_original_proofs_keep_exact_hashes_and_verify(self):
        import render_workstation_benchmarks as render
        rows=render.cuda_l2_rows()
        self.assertEqual(len(rows),18)
        for row in rows:
            proof=render.CUDA_L2.parent/row['proof']
            if BINARY is not None:
                result=subprocess.run([str(BINARY),'verify',str(proof)],capture_output=True,text=True,timeout=15)
                self.assertEqual(result.returncode,0,result.stdout+result.stderr)

    def test_bsgs_actual_proofs_keep_hashes_and_pass_native_beacon_verification(self):
        import render_workstation_benchmarks as render
        reports=[(render.BSGS_COLD,'827d97f979fefe53cb30bb68786314111e2724811609b12411934afae931ddff','fresh_process_wall_seconds'),
                 (render.BSGS_PREPARED,'aaff67cf798ea6ffff1a815d210620656c4dea5788760e8df9e4b8035176c917','online_complete_seconds')]
        count=0
        for path,digest,time_key in reports:
            for row in render.bsgs_rows(path,digest,time_key):
                count+=1
                if BINARY is not None:
                    result=subprocess.run([str(BINARY),'verify',str(path.parent/row['proof'])],capture_output=True,text=True,timeout=15)
                    self.assertEqual(result.returncode,0,result.stdout+result.stderr)
        self.assertEqual(count,40)
        for number in (1,2):
            path=bench.ROOT/f'docs/benchmarks/bsgs-2026-12-11/sprint-{number}/results.json'
            report=json.loads(path.read_text(encoding='utf-8-sig'))
            self.assertFalse(report['submitted'])
            self.assertTrue(report['existing_proofs_and_outcomes_preserved'])
            self.assertEqual(len(report['runs']),30)
            for row in report['runs']:
                self.assertFalse(row['submitted'])
                self.assertEqual(row['status'],'dry-run-verified')
                self.assertIsNone(row['record_ms'])
                self.assertIsNone(row['receipt'])
                proof=path.parent/row['proof']
                self.assertTrue(proof.resolve().is_relative_to(path.parent.resolve()))
                self.assertEqual(bench.sha(proof),row['proof_sha256'])
                bench.audit(json.loads(proof.read_text(encoding='utf-8-sig')))
                if BINARY is not None:
                    result=subprocess.run([str(BINARY),'verify',str(proof)],capture_output=True,text=True,timeout=15)
                    self.assertEqual(result.returncode,0,result.stdout+result.stderr)

    def test_current_workstation_matrix_covers_entire_dated_leaderboard(self):
        import render_workstation_benchmarks as render
        snapshot=json.loads(render.SITE.read_text(encoding='utf-8'))
        self.assertEqual(len(snapshot['curves']),47)
        page=(bench.ROOT/'docs/benchmarks.md').read_text(encoding='utf-8')
        catalog=page.split(f'## All {len(snapshot["curves"])} daily curves and live-site records',1)[1]
        shown=re.findall(r'^\| `([a-z0-9-]+)`(?: \(aux\))? \|',catalog,re.MULTILINE)
        self.assertEqual(shown,[curve['id'] for curve in snapshot['curves']])
        for curve in snapshot['curves']:
            record=curve['record']
            if record:
                self.assertIn(f'https://ecdlp.live/proof/{record["proof_id"]}',catalog)
        self.assertIn('midnight UTC drand anchor to submission arrival',catalog)
        live=json.loads((bench.ROOT/'docs/benchmarks/record-sprint-2026-12-14/audited-results.json').read_text(encoding='utf-8'))
        for row in live['results']+[live['additional_live_solve']]:
            self.assertIn(f'https://ecdlp.live/proof/{row["site_proof_id"]}',page)
        readme=(bench.ROOT/'README.md').read_text(encoding='utf-8')
        self.assertIn('docs/benchmarks/record-sprint-2026-12-14/audited-results.json',readme)
        self.assertIn(f'https://ecdlp.live/proof/{live["additional_live_solve"]["site_proof_id"]}',readme)

    def test_december_15_sprint_proofs_match_accepted_site_receipts(self):
        directory = bench.ROOT / 'docs/benchmarks/record-sprint-2026-12-15'
        report = json.loads((directory / 'audited-results.json').read_text(encoding='utf-8'))
        self.assertEqual(report['round'], 34829812)
        self.assertEqual(len(report['results']), 5)
        self.assertEqual(bench.sha(directory / report['sprint_log']), report['sprint_log_sha256'])
        self.assertEqual({row['curve'] for row in report['results']},
                         {'ecdlp-36', 'ecdlp-52', 'ss-36', 'ss-52', 'ss-68'})
        for row in report['results']:
            with self.subTest(curve=row['curve']):
                proof_path = directory / row['proof']
                outcome_path = directory / row['outcome']
                self.assertEqual(bench.sha(proof_path), row['proof_sha256'])
                self.assertEqual(bench.sha(outcome_path), row['outcome_sha256'])
                proof = json.loads(proof_path.read_text(encoding='utf-8'))
                outcome = json.loads(outcome_path.read_text(encoding='utf-8'))
                submission = outcome['receipt']['submission']
                self.assertTrue(outcome['receipt']['ok'] and row['site_accepted'])
                self.assertEqual(outcome['status'], 'accepted-outside-record')
                self.assertEqual((proof['curve_id'], proof['beacon']['round'], proof['compute_ms']),
                                 (row['curve'], report['round'], row['proof_compute_ms']))
                self.assertEqual((submission['curveId'], submission['round'], submission['computeMs'],
                                  submission['id'], submission['solveMs']),
                                 (row['curve'], report['round'], row['proof_compute_ms'],
                                  row['site_proof_id'], row['site_solve_ms']))
                self.assertEqual((submission['publicKeyHex'], submission['signatureHex']),
                                 (proof['public_key_compressed'], proof['signature_hex']))
                bench.audit(proof)
                if BINARY is not None:
                    result = subprocess.run([str(BINARY), 'verify', str(proof_path)],
                                            capture_output=True, text=True, timeout=15)
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_december_15_daily_extra_proofs_match_accepted_site_receipts(self):
        directory = bench.ROOT / 'docs/benchmarks/daily-extra-2026-12-15'
        report = json.loads((directory / 'audited-results.json').read_text(encoding='utf-8'))
        self.assertEqual(report['round'], 34829812)
        self.assertEqual(report['client_version'], 'v0.7.26')
        self.assertEqual({row['curve'] for row in report['results']},
                         {'ecdlp-64', 'ecdlp-80'})
        for row in report['results']:
            with self.subTest(curve=row['curve']):
                proof_path = directory / row['proof']
                receipt_path = directory / row['receipt']
                self.assertEqual(bench.sha(proof_path), row['proof_sha256'])
                self.assertEqual(bench.sha(receipt_path), row['receipt_sha256'])
                proof = json.loads(proof_path.read_text(encoding='utf-8'))
                receipt = json.loads(receipt_path.read_text(encoding='utf-8'))
                submission = receipt['submission']
                self.assertTrue(receipt['ok'] and row['site_accepted'])
                self.assertEqual((proof['curve_id'], proof['beacon']['round'], proof['compute_ms']),
                                 (row['curve'], report['round'], row['proof_compute_ms']))
                self.assertEqual((submission['curveId'], submission['round'], submission['computeMs'],
                                  submission['id'], submission['solveMs']),
                                 (row['curve'], report['round'], row['proof_compute_ms'],
                                  row['site_proof_id'], row['site_solve_ms']))
                self.assertEqual((submission['publicKeyHex'], submission['signatureHex']),
                                 (proof['public_key_compressed'], proof['signature_hex']))
                bench.audit(proof)
                if BINARY is not None:
                    result = subprocess.run([str(BINARY), 'verify', str(proof_path)],
                                            capture_output=True, text=True, timeout=15)
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.proof=json.loads(FIXTURE.read_text(encoding='utf-8'))
        self.item=dict(date='2026-12-08',repeat=0,round=self.proof['beacon']['round'],curve='ecdlp-36',
                       threads=self.proof['threads'],method='auto',status='verified',solve_wall_seconds=0.075,
                       compute_ms=self.proof['compute_ms'],proof='cases/proof.json',
                       native_beacon_target_signature_verified=True,independent_ecdsa_verified=True)
        proof_path=self.root/'cases/proof.json';proof_path.parent.mkdir();proof_path.write_bytes(FIXTURE.read_bytes())
        self.item['proof_sha256']=bench.sha(proof_path)
        self.report=dict(schema='ecdlp-participant/actual-curve-benchmarks/v1',complete=True,
                         utc='2026-12-08T00:00:00+00:00',binary_version='test only',binary_sha256='0'*64,
                         machine=dict(cpu='test only'),threads=self.proof['threads'],seconds=60,grace=10,
                         repeats=1,curves=['ecdlp-36'],methods=['auto'],conditions='test fixture; not a measurement',
                         beacons=[dict(date='2026-12-08',beacon=self.proof['beacon'])],runs=[self.item])

    def publish(self):
        report=self.root/'results.json';report.write_text(json.dumps(self.report))
        document=self.root/'page.md'
        if not document.exists():document.write_text('Keep before\n'+bench.START+'\nold\n'+bench.END+'\nKeep after\n')
        return SimpleNamespace(report=report,document=document,publish_directory=self.root/'published',binary=BINARY)

    def test_actual_proof_identity_and_independent_signature_required(self):
        bench.validate_proof(self.proof,self.item,self.proof['beacon'])
        for key,value in [('handle','WRONG'),('curve_id','ss-36'),('threads',99),('signature_hex','00'*10)]:
            changed=copy.deepcopy(self.proof);changed[key]=value
            with self.subTest(key=key),self.assertRaises(ValueError):
                bench.validate_proof(changed,self.item,self.proof['beacon'])
        beacon=copy.deepcopy(self.proof['beacon']);beacon['round']+=1
        with self.assertRaises(ValueError):bench.validate_proof(self.proof,self.item,beacon)

    def test_word_negation_claim_requires_that_engine(self):
        self.item['method']='word-negation'
        with self.assertRaisesRegex(ValueError,'word-negation engine'):
            bench.validate_proof(self.proof,self.item,self.proof['beacon'])

    def test_word_seeded_claim_requires_that_engine(self):
        self.item['method']='word-seeded'
        with self.assertRaisesRegex(ValueError,'word-seeded engine'):
            bench.validate_proof(self.proof,self.item,self.proof['beacon'])

    def test_word_seeded_negation_claim_requires_that_engine(self):
        self.item['method']='word-seeded-negation'
        with self.assertRaisesRegex(ValueError,'word-seeded-negation engine'):
            bench.validate_proof(self.proof,self.item,self.proof['beacon'])

    def test_published_evidence_hashes_and_actual_curve_proofs_survive_checkout(self):
        reports=sorted((bench.ROOT/'docs/benchmarks').glob('*/results.json'))
        self.assertTrue(reports,'the public benchmark evidence must be packaged')
        for report_path in reports:
            report=json.loads(report_path.read_text(encoding='utf-8-sig'))
            if report.get('schema') in ('ecdlp-participant/ss68-precomp-thread-sweep/v1',
                                        'ecdlp-participant/ss68-table29-actual-solves/v1'):
                continue  # Audited by dedicated seven-target tests above.
            if report.get('schema') in (
                'ecdlp-participant/benchmark/cuda-bsgs-streams-v1',
                'ecdlp-participant/benchmark/ss128-pcore-affinity-v1',
                'ecdlp-participant/benchmark/ss128-allcore-affinity-v1',
            ):
                continue  # Audited by dedicated signed-proof scripts in CI.
            if report.get('schema') in ('ecdlp-participant/cpu64-matched-signed-solve-audit/v1',
                                        'ecdlp-participant/ss68-live-repeated-signed-solve-audit/v1'):
                from render_workstation_benchmarks import cpu64_matched, ss68_cpu_repeated
                audit_report = (cpu64_matched if report['curve'] == 'ecdlp-64' else ss68_cpu_repeated)()
                self.assertEqual(audit_report, report)
                for item in report['records']:
                    with self.subTest(report=report_path.parent.name,proof=item['proof']):
                        path=(report_path.parent/item['proof']).resolve()
                        self.assertTrue(path.is_relative_to(report_path.parent.resolve()))
                        self.assertEqual(bench.sha(path),item['proof_sha256'])
                        if BINARY is not None:
                            result=subprocess.run([str(BINARY),'verify',str(path)],capture_output=True,text=True,timeout=30)
                            self.assertEqual(result.returncode,0,result.stdout+result.stderr)
                continue
            if report.get('schema') == 'ecdlp-participant/workstation-cpu-single-solve/v1':
                with self.subTest(report=report_path.parent.name,proof=report['proof']):
                    path=(report_path.parent/report['proof']).resolve()
                    self.assertTrue(path.is_relative_to(report_path.parent.resolve()))
                    self.assertEqual(bench.sha(path),report['proof_sha256'])
                    proof=json.loads(path.read_text(encoding='utf-8-sig'))
                    self.assertEqual(proof['curve_id'],report['curve'])
                    self.assertEqual(proof['beacon']['round'],report['round'])
                    bench.audit(proof)
                    if BINARY is not None:
                        result=subprocess.run([str(BINARY),'verify',str(path)],capture_output=True,text=True,timeout=30)
                        self.assertEqual(result.returncode,0,result.stdout+result.stderr)
                continue
            if report.get('schema') == 'ecdlp-participant/ss128-qthird-extension-benchmark/v1':
                from audit_ss128_qthird_extension_2026_12_23 import check
                self.assertEqual(check(), report)
                for item in report['rows']:
                    with self.subTest(report=report_path.parent.name,date=item['date'],variant=item['variant']):
                        path=report_path.parent/f"{item['date']}-{item['variant']}-proof.json"
                        self.assertEqual(bench.sha(path),item['proof_sha256'])
                        if BINARY is not None:
                            result=subprocess.run([str(BINARY),'verify',str(path)],capture_output=True,text=True,timeout=30)
                            self.assertEqual(result.returncode,0,result.stdout+result.stderr)
                continue
            if report.get('schema') == 'ecdlp-participant/ss128-qfourth-extension-benchmark/v1':
                from audit_ss128_qfourth_extension_2026_12_23 import check
                self.assertEqual(check(), report)
                for item in report['rows']:
                    with self.subTest(report=report_path.parent.name,date=item['date'],variant=item['variant']):
                        path=report_path.parent/f"{item['date']}-{item['variant']}-proof.json"
                        self.assertEqual(bench.sha(path),item['proof_sha256'])
                        if BINARY is not None:
                            result=subprocess.run([str(BINARY),'verify',str(path)],capture_output=True,text=True,timeout=30)
                            self.assertEqual(result.returncode,0,result.stdout+result.stderr)
                continue
            if report.get('schema') == 'ecdlp-participant/ss128-qfifth-screen-benchmark/v1':
                from audit_ss128_qfifth_screen_2026_12_23 import check
                self.assertEqual(check(), report)
                for item in report['rows']:
                    with self.subTest(report=report_path.parent.name,date=item['date'],variant=item['variant']):
                        path=report_path.parent/f"{item['date']}-{item['variant']}-proof.json"
                        self.assertEqual(bench.sha(path),item['proof_sha256'])
                        if BINARY is not None:
                            result=subprocess.run([str(BINARY),'verify',str(path)],capture_output=True,text=True,timeout=30)
                            self.assertEqual(result.returncode,0,result.stdout+result.stderr)
                continue
            if report.get('schema') == 'ecdlp-participant/ss128-qfifth-full-benchmark/v1':
                from audit_ss128_qfifth_full_2026_12_23 import check
                self.assertEqual(check(), report)
                for item in report['rows']:
                    with self.subTest(report=report_path.parent.name,date=item['date'],variant=item['variant']):
                        path=report_path.parent/f"{item['date']}-{item['variant']}-proof.json"
                        self.assertEqual(bench.sha(path),item['proof_sha256'])
                        if BINARY is not None:
                            result=subprocess.run([str(BINARY),'verify',str(path)],capture_output=True,text=True,timeout=30)
                            self.assertEqual(result.returncode,0,result.stdout+result.stderr)
                continue
            for item in report['runs']:
                if item.get('status','verified') not in ('verified', 'verified-native'):continue
                with self.subTest(report=report_path.parent.name,proof=item['proof']):
                    path=(report_path.parent/item['proof']).resolve()
                    self.assertTrue(path.is_relative_to(report_path.parent.resolve()))
                    self.assertEqual(bench.sha(path),item['proof_sha256'])
                    proof=json.loads(path.read_text(encoding='utf-8'))
                    curve=item.get('curve',report.get('curve'))
                    round_number=item.get('round',report.get('round'))
                    self.assertIsNotNone(curve)
                    self.assertIsNotNone(round_number)
                    self.assertEqual(proof['curve_id'],curve)
                    self.assertEqual(proof['beacon']['round'],round_number)
                    if 'curve' in report:
                        self.assertEqual(proof['curve_id'],report['curve'])
                    if 'round' in report:
                        self.assertEqual(proof['beacon']['round'],report['round'])
                    # The independent Python oracle covers prime-field curves.
                    # Characteristic-three proofs use the native verifier and
                    # the dedicated signed-site-bundle audit instead.
                    if proof['curve_id'] not in ('char3-97', 'char3-163'):
                        bench.audit(proof)
                    if BINARY is not None:
                        result=subprocess.run([str(BINARY),'verify',str(path)],capture_output=True,text=True,timeout=30)
                        self.assertEqual(result.returncode,0,result.stdout+result.stderr)

    def test_incomplete_cases_never_supply_a_solve_time_median(self):
        self.report['repeats']=2
        self.report['runs'].append(dict(self.item,repeat=1,status='incomplete',solve_wall_seconds=0.000001))
        result=bench.summaries(self.report)[0]
        self.assertEqual(result['verified'],1);self.assertIsNone(result['median_wall_seconds'])
        self.report['runs'][1]['status']='verified'
        self.assertIsNotNone(bench.summaries(self.report)[0]['median_wall_seconds'])

    def test_missing_or_duplicate_cases_cannot_be_presented_as_a_complete_series(self):
        self.report['methods'].append('native')
        with self.assertRaises(ValueError):bench.summaries(self.report)
        self.report['methods']=['auto'];self.report['runs'].append(copy.deepcopy(self.item))
        with self.assertRaises(ValueError):bench.summaries(self.report)

    def test_publish_preserves_notes_and_exports_only_verified_proofs(self):
        if BINARY is None:self.skipTest('supply --binary for native publication proof checks')
        args=self.publish();bench.render(args)
        text=args.document.read_text()
        self.assertTrue(text.startswith('Keep before\n'));self.assertTrue(text.endswith('Keep after\n'))
        self.assertIn('0.075 s',text)
        self.assertIn('Single method measured',text)
        self.assertIn('no method ranking',text)
        self.assertEqual((args.publish_directory/'cases/proof.json').read_bytes(),FIXTURE.read_bytes())
        self.assertFalse((args.publish_directory/'checkpoint.bin').exists())
        with self.assertRaises(ValueError):bench.render(args)

    def test_publication_rechecks_beacon_authenticity_with_native_verifier(self):
        if BINARY is None:self.skipTest('supply --binary for native publication proof checks')
        self.proof['beacon']['randomness']='00'*32
        path=self.root/self.item['proof'];path.write_text(json.dumps(self.proof))
        self.item['proof_sha256']=bench.sha(path)
        # The ECDSA audit alone intentionally does not check the BLS beacon.
        bench.validate_proof(self.proof,self.item,self.proof['beacon'])
        args=self.publish();before=args.document.read_bytes()
        with self.assertRaisesRegex(ValueError,'native publication proof verification failed'):
            bench.render(args)
        self.assertEqual(args.document.read_bytes(),before)
        self.assertFalse(args.publish_directory.exists())

    def test_corrupt_proof_hash_or_escaped_path_leaves_page_and_destination_unchanged(self):
        for path,digest in [('cases/proof.json','1'*64),('../outside.json',self.item['proof_sha256'])]:
            with self.subTest(path=path):
                self.item['proof']=path;self.item['proof_sha256']=digest
                args=self.publish();before=args.document.read_bytes()
                with self.assertRaises(ValueError):bench.render(args)
                self.assertEqual(args.document.read_bytes(),before)
                self.assertFalse(args.publish_directory.exists())

    def test_partial_series_and_invalid_marker_refused_before_publishing(self):
        self.report['complete']=False;args=self.publish()
        with self.assertRaises(ValueError):bench.render(args)
        self.report['complete']=True;args=self.publish();args.document.write_text('Keep this')
        with self.assertRaises(ValueError):bench.render(args)
        self.assertEqual(args.document.read_text(),'Keep this');self.assertFalse(args.publish_directory.exists())

    def test_actual_signed_daily_solve_uses_fresh_state_and_verifies(self):
        if BINARY is None:self.skipTest('supply --binary for actual challenge process checks')
        output=self.root/'run'
        command=[sys.executable,str(bench.ROOT/'scripts/benchmark_cpu.py'),'run','--binary',str(BINARY),
                 '--out',str(output),'--curves','ecdlp-36','ss-36','--methods','auto','native','mov',
                 '--dates','2026-12-08','--threads','2','--seconds','5','--grace','5']
        result=subprocess.run(command,capture_output=True,text=True,timeout=60)
        self.assertEqual(result.returncode,0,result.stdout+result.stderr)
        report=json.loads((output/'results.json').read_text());self.assertTrue(report['complete'])
        self.assertEqual(len(report['runs']),5)
        self.assertTrue(all(x['status']=='verified' for x in report['runs']))
        self.assertTrue(all(x['native_beacon_target_signature_verified'] and x['independent_ecdsa_verified'] for x in report['runs']))
        self.assertNotEqual(subprocess.run(command,capture_output=True,text=True,timeout=15).returncode,0)

    def test_unfinished_actual_80_bit_search_is_not_a_benchmark_result(self):
        if BINARY is None:self.skipTest('supply --binary for actual challenge process checks')
        output=self.root/'unfinished'
        command=[sys.executable,str(bench.ROOT/'scripts/benchmark_cpu.py'),'run','--binary',str(BINARY),
                 '--out',str(output),'--curves','ecdlp-80','--methods','auto','--dates','2026-12-08',
                 '--threads','1','--seconds','1','--grace','4']
        result=subprocess.run(command,capture_output=True,text=True,timeout=20)
        self.assertEqual(result.returncode,0,result.stdout+result.stderr)
        report=json.loads((output/'results.json').read_text());self.assertTrue(report['complete'])
        if report['runs'][0]['status']=='verified':self.skipTest('actual challenge finished before the budget')
        self.assertEqual(report['runs'][0]['status'],'incomplete')
        self.assertNotIn('solve_wall_seconds',report['runs'][0])
        self.assertIsNone(bench.summaries(report)[0]['median_wall_seconds'])


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path)
    args,rest=parser.parse_known_args()
    if args.binary:BINARY=args.binary.resolve(strict=True)
    unittest.main(argv=[__file__,*rest])
