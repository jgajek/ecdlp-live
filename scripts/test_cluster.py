"""Native mutual-TLS cluster process tests; no NVIDIA hardware or live submissions.

python scripts/test_cluster.py --binary PATH -v
Add --cuda --device 0 to run the historical solve on real NVIDIA hardware.
"""
import argparse
import base64
import hashlib
import json
import os
import queue
import shutil
from pathlib import Path
import socket
import ssl
import struct
import subprocess
import tempfile
import threading
import time
import unittest

from audit_ecdsa import audit

ROOT = Path(__file__).resolve().parents[1]
BINARY = None
CUDA_DEVICE = None
OUTPUT_DIR = None
MAX_BATCH = 68 + 48*8192


class ClusterTests(unittest.TestCase):
    def setUp(self):
        if OUTPUT_DIR is None:
            self.temp = tempfile.TemporaryDirectory(prefix="ecdlp cluster '")
            self.addCleanup(self.temp.cleanup)
            self.root = Path(self.temp.name)
        else:
            self.root = OUTPUT_DIR / self.id().split(".")[-1]
            self.root.mkdir()
        self.identities = self.root / "tls"
        self.children = []
        self.addCleanup(self.stop_children)
        self.call("cluster", "tls-init", "--directory", self.identities,
                  "--server-name", "localhost", "--workers", "worker1,worker2")

    def call(self, *args, ok=True, timeout=45, cwd=None):
        result = subprocess.run([str(BINARY), *map(str, args)], capture_output=True,
                                text=True, encoding="utf-8", timeout=timeout, cwd=cwd)
        if ok:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        return result

    def spawn(self, *args, cwd=None):
        log = (self.root / f"process-{len(self.children)}.log").open("wb")
        process = subprocess.Popen([str(BINARY), *map(str, args)], stdin=subprocess.DEVNULL,
                                   stdout=log, stderr=log, cwd=cwd,
                                   creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
        self.children.append((process, log))
        return process

    def stop_children(self):
        for process, log in reversed(self.children):
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)
            log.close()

    def wait_ok(self, process, timeout=40):
        code = process.wait(timeout=timeout)
        log = next(log for child, log in self.children if child is process)
        log.flush()
        details = Path(log.name).read_text(encoding="utf-8", errors="replace")[-8000:] if code else ""
        self.assertEqual(code, 0, details)

    def wait_for(self, predicate, seconds=20):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            value = predicate()
            if value:
                return value
            time.sleep(0.05)
        logs = "\n".join(p.read_text(encoding="utf-8", errors="replace")
                         for p in self.root.glob("process-*.log"))
        self.fail("condition timed out\n" + logs[-5000:])

    def prepare(self, curve="ecdlp-80", dp=4):
        self.directory = self.root / "job"
        self.call("cluster", "prepare", "--curve", curve, "--handle", "cluster_test",
                  "--date", "2026-12-06", "--beacon", ROOT / "fixtures/beacon-2026-12-06.json",
                  "--dp-bits", dp, "--directory", self.directory)
        self.manifest = json.loads((self.directory / "job.json").read_text(encoding="utf-8"))
        self.job = self.manifest["job_id"]
        self.stop_file = self.root / "stop-server"

    def start_server(self):
        self.stop_file.unlink(missing_ok=True)
        ready = self.directory / "server-ready.json"
        ready.unlink(missing_ok=True)
        self.server = self.spawn("cluster", "serve", "--directory", self.directory,
                                 "--tls", self.identities / "server", "--listen", "127.0.0.1:0",
                                 "--stop-file", self.stop_file, "--max-seconds", 60)
        self.wait_for(lambda: ready.exists())
        self.address = json.loads(ready.read_text(encoding="utf-8"))["address"]
        host, port = self.address.rsplit(":", 1)
        self.endpoint = (host, int(port))

    def stop_server(self):
        self.stop_file.write_text("stop", encoding="utf-8")
        self.assertEqual(self.server.wait(timeout=15), 0)

    def remote(self):
        return json.loads(self.call("cluster", "remote-status", "--connect", self.address,
                                    "--server-name", "localhost", "--tls", self.identities / "worker1",
                                    "--job-id", self.job).stdout)

    def context(self, identity="worker1", certificate=True, authority=None):
        authority = authority or self.identities
        ca = ssl.DER_cert_to_PEM_cert((self.identities / "ca.der").read_bytes())
        context = ssl.create_default_context(cadata=ca)
        context.minimum_version = ssl.TLSVersion.TLSv1_3
        context.set_alpn_protocols(["ecdlp-cluster/1"])
        if certificate:
            directory = authority / identity
            cert = directory / "certificate-test.pem"
            key = directory / "key-test.pem"
            cert.write_text(ssl.DER_cert_to_PEM_cert((directory / "identity.der").read_bytes()), encoding="ascii")
            key.write_bytes(b"-----BEGIN PRIVATE KEY-----\n"
                            + base64.encodebytes((directory / "identity.key").read_bytes())
                            + b"-----END PRIVATE KEY-----\n")
            context.load_cert_chain(cert, key)
        return context

    def connect(self, **kwargs):
        stream = self.context(**kwargs).wrap_socket(socket.create_connection(self.endpoint, timeout=4),
                                                    server_hostname="localhost")
        stream.settimeout(5)
        return stream

    @staticmethod
    def send(stream, data):
        stream.sendall(struct.pack("<I", len(data)) + data)

    @staticmethod
    def receive_raw(stream, limit=65536):
        def exact(count):
            out = bytearray()
            while len(out) < count:
                value = stream.recv(count-len(out))
                if not value:
                    raise EOFError("peer closed frame")
                out.extend(value)
            return out
        count, = struct.unpack("<I", exact(4))
        if not 0 < count <= limit:
            raise ValueError("unbounded reply")
        return bytes(exact(count))

    @staticmethod
    def receive(stream):
        return json.loads(ClusterTests.receive_raw(stream))

    def hello(self, stream, stream_id):
        self.send(stream, json.dumps({"schema": "ecdlp-participant/cluster-wire/v1",
                                     "job_id": self.job, "stream": stream_id.hex()}).encode())
        return self.receive(stream)

    def worker_args(self, identity="worker1", state=None, *extra):
        return ["cluster", "worker", "--connect", self.address, "--server-name", "localhost",
                "--tls", str(self.identities / identity), "--job-id", self.job,
                "--state-dir", str(state or self.root / "state"),
                *([] if "--backend" in extra else ["--backend", "cpu-check"]),
                *([] if "--seconds" in extra else ["--seconds", "30"]), *extra]

    def test_workers_solve_a_real_daily_target_over_mutual_tls(self):
        self.prepare("ecdlp-36", 4)
        self.start_server()
        hardware = [] if CUDA_DEVICE is None else ["--backend", "cuda", "--devices", str(CUDA_DEVICE), "--gpu-threads", "128", "--seconds", "120"]
        one = self.spawn(*self.worker_args("worker1", self.root / "one", *hardware))
        two = self.spawn(*self.worker_args("worker2", self.root / "two", *hardware))
        self.wait_ok(one, 150 if CUDA_DEVICE is not None else 40)
        self.wait_ok(two, 150 if CUDA_DEVICE is not None else 40)
        proof = self.directory / "proof.json"
        self.assertTrue(proof.exists())
        self.call("verify", proof)
        audit(json.loads(proof.read_text(encoding="utf-8")))
        status = self.remote()
        self.assertTrue(status["solution_verified"])
        self.assertGreater(status["reported_operations"], 0)
        original = proof.read_bytes()
        self.stop_server()
        self.start_server()
        self.assertTrue(self.remote()["solution_verified"])
        self.assertEqual(proof.read_bytes(), original)
        self.stop_server()

    def test_lost_ack_and_hard_coordinator_crash_replay_the_identical_saved_batch(self):
        self.prepare()
        self.start_server()
        stream_id = bytes([7])*16
        stream = self.connect()
        welcome = self.hello(stream, stream_id)
        payload = bytes.fromhex(self.job) + bytes.fromhex(welcome["worker"]) + struct.pack("<QQI", 1, 123, 0)
        self.send(stream, payload)
        stream.close()  # Do not receive the ACK.
        self.wait_for(lambda: self.remote()["reported_operations"] == 123)
        original = (self.directory / "points.log").read_bytes()
        self.server.kill()
        self.server.wait(timeout=10)
        self.start_server()
        self.assertEqual(self.remote()["reported_operations"], 123)
        state = self.root / "saved-state"
        directory = state / self.job / "device-0"
        directory.mkdir(parents=True)
        cert = (self.identities / "worker1/identity.der").read_bytes()
        saved = {"schema": "ecdlp-participant/worker-state/v1", "job_id": self.job,
                 "certificate_sha256": hashlib.sha256(cert).hexdigest(), "stream": stream_id.hex(),
                 "next_sequence": 1, "pending_hex": payload.hex(),
                 "pending_sha256": hashlib.sha256(bytes.fromhex(self.job)+payload).hexdigest()}
        (directory / "state.json").write_text(json.dumps(saved), encoding="utf-8")
        replay = self.worker_args("worker1", state, "--replay-only")
        index = replay.index("--backend")
        del replay[index:index+2]  # Default CUDA backend must not be initialized for replay-only.
        self.call(*replay)
        updated = json.loads((directory / "state.json").read_text(encoding="utf-8"))
        self.assertEqual(updated["next_sequence"], 2)
        self.assertIsNone(updated["pending_hex"])
        self.assertEqual((self.directory / "points.log").read_bytes(), original)
        self.assertEqual(self.remote()["reported_operations"], 123)
        self.stop_server()

    def test_certificate_roles_identity_binding_size_bounds_and_sequence_leases(self):
        self.prepare()
        self.start_server()
        foreign = self.root / "foreign"
        self.call("cluster", "tls-init", "--directory", foreign,
                  "--server-name", "localhost", "--workers", "intruder")
        for kwargs in ({"certificate": False}, {"identity": "server"},
                       {"identity": "intruder", "authority": foreign}):
            with self.assertRaises((ssl.SSLError, OSError, EOFError)):
                with self.connect(**kwargs) as stream:
                    self.hello(stream, bytes([1])*16)
        with self.connect() as stream:
            welcome = self.hello(stream, bytes([1])*16)
            self.assertTrue(welcome["ok"])
            with self.connect() as duplicate:
                self.assertEqual(self.hello(duplicate, bytes([1])*16)["error"], "stream-busy")
            # A valid worker certificate cannot claim another certificate's stream.
            payload = bytes.fromhex(self.job) + bytes([0x42])*16 + struct.pack("<QQI", 1, 123, 0)
            self.send(stream, payload)
            with self.assertRaises((ssl.SSLError, OSError, EOFError)):
                self.receive(stream)
        with self.connect() as stream:
            self.hello(stream, bytes([2])*16)
            stream.sendall(struct.pack("<I", MAX_BATCH+1))
            with self.assertRaises((ssl.SSLError, OSError, EOFError)):
                self.receive(stream)
        self.assertEqual(self.remote()["reported_operations"], 0)
        self.assertEqual((self.directory / "points.log").stat().st_size, 40)
        bad = self.worker_args()
        bad[bad.index("localhost")] = "wrong.invalid"
        self.call(*bad, ok=False)
        bad = self.worker_args()
        bad[bad.index(self.job)] = "00"*32
        self.call(*bad, ok=False)
        self.stop_server()

    def test_multidevice_streams_and_shutdown_keep_durable_worker_state(self):
        self.prepare("ecdlp-80", 22)
        self.start_server()
        state = self.root / "multiple"
        process = self.spawn(*self.worker_args("worker1", state, "--devices", "0,1", "--seconds", "2"))
        self.assertEqual(process.wait(timeout=15), 0)
        status = self.remote()
        self.assertEqual(status["workers"], 2)
        identities = []
        for index in (0, 1):
            value = json.loads((state / self.job / f"device-{index}/state.json").read_text(encoding="utf-8"))
            identities.append(value["stream"])
            self.assertGreater(value["next_sequence"], 1)
        self.assertNotEqual(*identities)
        self.stop_server()

    def test_real_worker_crash_before_ack_preserves_the_transmitted_batch(self):
        self.prepare("ecdlp-80", 22)
        self.start_server()
        self.context("server")  # Write PEM test identities for Python's independent TLS stack.
        proxy_tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        proxy_tls.minimum_version = ssl.TLSVersion.TLSv1_3
        proxy_tls.verify_mode = ssl.CERT_REQUIRED
        proxy_tls.load_verify_locations(cadata=ssl.DER_cert_to_PEM_cert((self.identities / "ca.der").read_bytes()))
        proxy_tls.load_cert_chain(self.identities / "server/certificate-test.pem",
                                  self.identities / "server/key-test.pem")
        proxy_tls.set_alpn_protocols(["ecdlp-cluster/1"])
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(5)
        address = f"127.0.0.1:{listener.getsockname()[1]}"
        sent = queue.Queue(maxsize=1)
        release = threading.Event()

        def proxy():
            try:
                with listener:
                    raw, _ = listener.accept()
                    raw.settimeout(5)
                    with proxy_tls.wrap_socket(raw, server_side=True) as frontend, self.connect() as backend:
                        self.send(backend, self.receive_raw(frontend))
                        self.send(frontend, self.receive_raw(backend))
                        payload = self.receive_raw(frontend, MAX_BATCH)
                        self.send(backend, payload)
                        ack = self.receive(backend)
                        if not ack.get("durable"):
                            raise ValueError("backend did not acknowledge durable storage")
                        sent.put(payload)
                        release.wait(5)  # Deliberately withhold the ACK from the native worker.
            except Exception as error:
                if sent.empty():
                    sent.put(error)

        thread = threading.Thread(target=proxy)
        thread.start()
        state = self.root / "interrupted"
        args = self.worker_args("worker1", state)
        args[args.index(self.address)] = address
        process = self.spawn(*args)
        try:
            payload = sent.get(timeout=10)
            self.assertIsInstance(payload, bytes, repr(payload))
            path = state / self.job / "device-0/state.json"
            pending = json.loads(path.read_text(encoding="utf-8"))
            self.assertEqual(pending["pending_hex"], payload.hex())
            self.assertEqual(pending["pending_sha256"], hashlib.sha256(bytes.fromhex(self.job)+payload).hexdigest())
            process.kill()
            process.wait(timeout=10)
        finally:
            release.set()
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)
            thread.join(timeout=10)
            self.assertFalse(thread.is_alive())
        original = (self.directory / "points.log").read_bytes()
        self.call(*self.worker_args("worker1", state, "--replay-only"))
        self.assertEqual((self.directory / "points.log").read_bytes(), original)
        pending = json.loads(path.read_text(encoding="utf-8"))
        self.assertIsNone(pending["pending_hex"])
        self.assertEqual(pending["next_sequence"], 2)
        self.stop_server()

    def test_graceful_shutdown_interrupts_idle_authenticated_connections(self):
        self.prepare()
        self.start_server()
        with self.connect() as stream:
            self.hello(stream, bytes([3])*16)
            started = time.monotonic()
            if os.name == "posix":
                self.server.terminate()  # Native SIGTERM handler must flush and exit cleanly.
            else:
                self.stop_file.write_text("stop", encoding="utf-8")
            self.assertEqual(self.server.wait(timeout=5), 0)
            self.assertLess(time.monotonic()-started, 5)
        status = json.loads((self.directory / "server-status.json").read_text(encoding="utf-8"))
        self.assertEqual(status["reported_operations"], 0)

    def setup_args(self, directory, *extra):
        return ("cluster", "init", "--directory", directory, "--host", "localhost",
                "--handle", "cluster_test", "--curve", "ecdlp-36", "--workers", "one,two",
                "--date", "2026-12-06", "--beacon", ROOT / "fixtures/beacon-2026-12-06.json",
                *extra)

    def test_portable_profiles_start_check_and_resume_without_connection_flags(self):
        bundle = self.root / "cluster bundle"
        with socket.socket() as port, socket.socket() as join:
            port.bind(("127.0.0.1", 0))
            join.bind(("127.0.0.1", 0))
            number = port.getsockname()[1]
            join_number = join.getsockname()[1]
        self.call(*self.setup_args(bundle, "--port", number, "--join-port", join_number, "--listen-ip", "127.0.0.1"))
        config = bundle / "cluster.json"
        saved = config.read_bytes()
        self.call(*self.setup_args(bundle), ok=False)
        self.assertEqual(config.read_bytes(), saved)
        workers = []
        for name in ("one", "two"):
            source = bundle / "workers" / name
            self.assertEqual({p.name for p in source.iterdir()},
                             {"ca.der", "identity.der", "identity.key", "server-name.txt", "cluster.json", "START-HERE.txt"})
            destination = self.root / ("copied worker ' " + name)
            shutil.copytree(source, destination)
            workers.append(destination)
        self.directory = bundle / "job"
        ready = self.directory / "server-ready.json"
        self.assertIn("cluster check --offline", (bundle / "START-HERE.txt").read_text(encoding="utf-8"))
        server = self.spawn("cluster", "start", "--seconds", "240", cwd=bundle)
        self.wait_for(ready.exists)
        self.call("cluster", "check", "--config", config)
        self.call("cluster", "check", "--offline", cwd=bundle, ok=False)
        self.call("cluster", "check", cwd=workers[0])
        self.call("cluster", "check", "--offline", cwd=workers[0], ok=False)
        backend = "cpu-check" if CUDA_DEVICE is None else "cuda"
        for folder in workers:
            # Small launches for the optional real-GPU historical test.
            if CUDA_DEVICE is not None:
                profile = json.loads((folder / "cluster.json").read_text(encoding="utf-8"))
                profile["settings"]["worker"]["gpu_threads"] = 128
                (folder / "cluster.json").write_text(json.dumps(profile), encoding="utf-8")
        # A collision search has variable work even for this small historical
        # target. Wait for the verified result with diagnostic logs instead of
        # assuming a successful, time-limited worker must have found it. Leave
        # enough budget for loaded CI hosts and startup/profile checks.
        processes = [self.spawn("cluster", "start", "--backend", backend, "--seconds", "150",
                                "--devices", str(CUDA_DEVICE or 0), cwd=folder) for folder in workers]
        proof = self.directory / "proof.json"
        self.wait_for(proof.exists, seconds=120)
        for process in processes:
            self.wait_ok(process, 45)
        self.assertTrue(proof.exists())
        self.call("verify", proof)
        audit(json.loads(proof.read_text(encoding="utf-8")))
        original = proof.read_bytes()
        status = json.loads(self.call("cluster", "check", cwd=workers[1]).stdout)
        self.assertTrue(status["solution_verified"])
        # Re-run the default CUDA profile after completion: no GPU is initialized,
        # and each relocated profile resumes exactly its own saved stream.
        self.call("cluster", "start", "--replay-only", cwd=workers[0])
        self.assertEqual(proof.read_bytes(), original)
        self.assertTrue(list((workers[0] / "worker-state").rglob("state.json")))
        # Restart the coordinator from its unchanged profile and replay its journal.
        server.kill()
        server.wait(timeout=10)
        self.assertTrue(json.loads(self.call("cluster", "check", "--offline", cwd=bundle).stdout)["solution_verified"])
        ready.unlink()
        server = self.spawn("cluster", "start", "--config", config, "--seconds", "10")
        self.wait_for(ready.exists)
        self.assertTrue(json.loads(self.call("cluster", "check", "--config", config).stdout)["solution_verified"])
        self.wait_ok(server)
        self.assertEqual(proof.read_bytes(), original)

    def test_default_profile_discovery_is_explicit_when_ambiguous(self):
        missing = self.call("cluster", "start", cwd=self.root, ok=False)
        self.assertIn("No cluster profile found", missing.stderr)
        bundle = self.root / "cluster"
        self.call(*self.setup_args(bundle))
        status = json.loads(self.call("cluster", "check", "--offline", cwd=self.root).stdout)
        self.assertEqual(status["reported_operations"], 0)
        # Two plausible profiles must never silently select the wrong daily job.
        shutil.copyfile(bundle / "cluster.json", self.root / "cluster.json")
        for command in ("start", "check"):
            result = self.call("cluster", command, cwd=self.root, ok=False)
            self.assertIn("Multiple cluster profiles found", result.stderr)
        self.call("cluster", "check", "--offline", "--config", bundle / "cluster.json", cwd=self.root)

    def test_setup_and_profiles_fail_closed_without_overwriting_keys(self):
        bundle = self.root / "invalid setup"
        for extra in [("--workers", "One,one"), ("--workers", "CON"),
                      ("--host", "0.0.0.0"), ("--curve", "bls12-381"),
                      ("--date", "2026-12-05")]:
            args = list(self.setup_args(bundle))
            args[args.index(extra[0])+1] = extra[1]
            self.call(*args, ok=False)
            self.assertFalse(bundle.exists())
        self.call(*self.setup_args(bundle))
        config = bundle / "workers/one/cluster.json"
        original = json.loads(config.read_text(encoding="utf-8"))
        for mutate in [lambda p: p.update(schema="future"),
                       lambda p: p.update(typo=True),
                       lambda p: p["settings"]["worker"].update(gpu_threads=0),
                       lambda p: p["settings"]["worker"].update(seconds=0),
                       lambda p: p["settings"]["worker"].update(flush_ms=0)]:
            changed = json.loads(json.dumps(original))
            mutate(changed)
            config.write_text(json.dumps(changed), encoding="utf-8")
            self.call("cluster", "start", "--config", config, "--backend", "cpu-check", ok=False)
        self.assertFalse((config.parent / "worker-state").exists())
        self.call("cluster", "start", "--config", bundle / "cluster.json", "--devices", "0", ok=False)
        root_profile = json.loads((bundle / "cluster.json").read_text(encoding="utf-8"))
        root_profile["settings"]["monitor"]["job_id"] = "00"*32
        (bundle / "cluster.json").write_text(json.dumps(root_profile), encoding="utf-8")
        self.call("cluster", "start", "--config", bundle / "cluster.json", ok=False)

    def start_password_cluster(self, directory=None):
        self.bundle = directory or self.root / "password cluster"
        # Reserve two ports together so the join listener cannot collide with
        # the work listener even when CI runs other network tests concurrently.
        with socket.socket() as work, socket.socket() as join:
            work.bind(("127.0.0.1", 0))
            join.bind(("127.0.0.1", 0))
            self.work_port, self.join_port = work.getsockname()[1], join.getsockname()[1]
        self.call(*self.setup_args(self.bundle, "--port", self.work_port,
                                  "--join-port", self.join_port, "--listen-ip", "127.0.0.1"))
        self.password_path = self.bundle / "join-password.txt"
        self.enrollment = f"localhost:{self.join_port}"
        self.directory = self.bundle / "job"
        self.config = self.bundle / "cluster.json"
        self.resume_password_cluster()

    def resume_password_cluster(self):
        ready = self.directory / "server-ready.json"
        ready.unlink(missing_ok=True)
        self.server = self.spawn("cluster", "start", "--config", self.config, "--seconds", "150")
        self.wait_for(ready.exists)

    def enroll(self, folder, *extra, ok=True):
        values = {"--connect": self.enrollment, "--password-file": self.password_path, "--directory": folder}
        self.assertEqual(len(extra) % 2, 0)
        values.update(zip(extra[::2], extra[1::2]))
        args = [value for pair in values.items() for value in pair]
        return self.call("cluster", "join", *args, "--no-start", ok=ok)

    def assign(self, *extra):
        return self.call("cluster", "assign", "--config", self.config, *extra)

    def test_password_join_rejects_wrong_password_and_does_not_store_it(self):
        self.start_password_cluster()
        wrong = self.root / "wrong-password.txt"
        wrong.write_text("incorrect-password", encoding="utf-8")
        failed = self.root / "rejected-worker"
        result = self.enroll(failed, "--password-file", wrong, ok=False)
        self.assertIn("authentication failed", result.stderr)
        self.assertFalse(failed.exists())
        time.sleep(1.1)  # Enrollment is globally limited to one attempt per second.
        worker = self.root / "joined worker"
        self.enroll(worker)
        profile = json.loads((worker / "cluster.json").read_text(encoding="utf-8"))
        self.assertEqual(profile["settings"]["role"], "agent")
        password = self.password_path.read_bytes()
        for path in worker.rglob("*"):
            if path.is_file():
                self.assertNotIn(password, path.read_bytes())
        original_key = (worker / "identity.key").read_bytes()
        self.enroll(worker, ok=False)
        self.assertEqual((worker / "identity.key").read_bytes(), original_key)
        # Password rotation affects new joins; the enrolled identity keeps working.
        self.password_path.write_text("replacement-password", encoding="utf-8")
        self.assertIsNotNone(json.loads(self.call("cluster", "check", cwd=worker).stdout)["job_id"])
        self.assign("--pause")
        automatic = self.root / "worker"
        result = self.call("cluster", "join", "--connect", self.enrollment, "--password-file",
                           self.password_path, "--directory", automatic, "--backend", "cpu-check", "--seconds", "1")
        self.assertIn("Worker stopped", result.stdout)  # join starts the agent by default.
        self.assertTrue((automatic / "START-HERE.txt").exists())
        self.call("cluster", "start", "--replay-only", cwd=self.root)  # Finds worker/cluster.json.

    def test_joined_agent_polls_pauses_switches_jobs_and_survives_coordinator_restart(self):
        self.start_password_cluster()
        self.assign("--pause")
        worker = self.root / "agent"
        self.enroll(worker, "--backend", "cpu-check")
        agent = self.spawn("cluster", "start", "--config", worker / "cluster.json", "--seconds", "45")
        time.sleep(0.5)
        self.assertFalse((self.directory / "proof.json").exists())
        self.assign("--job", self.directory)
        self.wait_for(lambda: (self.directory / "proof.json").exists(), seconds=25)
        first = (self.directory / "proof.json").read_bytes()
        audit(json.loads(first))
        self.assign("--pause")
        self.wait_for(lambda: json.loads(self.call("cluster", "check", cwd=worker).stdout)["job_id"] is None)
        self.server.kill()
        self.server.wait(timeout=10)
        self.resume_password_cluster()
        self.assign("--curve", "ss-36", "--date", "2026-12-06", "--beacon",
                    ROOT / "fixtures/beacon-2026-12-06.json", "--dp-bits", "4")
        catalog = json.loads((self.bundle / "catalog.json").read_text(encoding="utf-8"))
        next_id = catalog["active"]
        next_job = self.bundle / catalog["jobs"][next_id]
        self.wait_for(lambda: (next_job / "proof.json").exists(), seconds=25)
        audit(json.loads((next_job / "proof.json").read_text(encoding="utf-8")))
        self.call("verify", next_job / "proof.json")
        self.assertEqual((self.directory / "proof.json").read_bytes(), first)
        self.wait_ok(agent, timeout=60)
        jobs = [p for p in (worker / "worker-state").iterdir() if p.is_dir()]
        self.assertEqual(len(jobs), 2)
        self.assertTrue(json.loads(self.call("cluster", "check", "--config", self.config).stdout)["solution_verified"])

    def test_enrolled_worker_replays_old_job_after_assignment_changes(self):
        self.start_password_cluster()
        worker = self.root / "replay agent"
        self.enroll(worker)
        old = json.loads((self.directory / "job.json").read_text(encoding="utf-8"))["job_id"]
        certificate = (worker / "identity.der").read_bytes()
        stream = bytes([0x31])*16
        worker_id = hashlib.sha256(b"ecdlp-worker/v1"+certificate+stream).digest()[:16]
        raw = bytes.fromhex(old)+worker_id+struct.pack("<QQI", 1, 321, 0)
        state_dir = worker / "worker-state" / old / "device-0"
        state_dir.mkdir(parents=True)
        state = {"schema": "ecdlp-participant/worker-state/v1", "job_id": old,
                 "certificate_sha256": hashlib.sha256(certificate).hexdigest(), "stream": stream.hex(),
                 "next_sequence": 1, "pending_hex": raw.hex(),
                 "pending_sha256": hashlib.sha256(bytes.fromhex(old)+raw).hexdigest()}
        state_file = state_dir / "state.json"
        state_file.write_text(json.dumps(state), encoding="utf-8")
        self.assign("--curve", "ecdlp-52", "--date", "2026-12-06", "--beacon",
                    ROOT / "fixtures/beacon-2026-12-06.json")
        self.call("cluster", "check", cwd=worker)  # Loads the new assignment.
        self.server.kill()
        self.server.wait(timeout=10)
        relocated = self.root / "relocated coordinator"
        shutil.move(str(self.bundle), relocated)
        self.bundle = relocated
        self.directory = relocated / "job"
        self.config = relocated / "cluster.json"
        self.resume_password_cluster()
        self.call("cluster", "start", "--replay-only", "--devices", "1", cwd=worker)
        saved = json.loads(state_file.read_text(encoding="utf-8"))
        self.assertIsNone(saved["pending_hex"])
        self.assertEqual(saved["next_sequence"], 2)
        first = (self.directory / "points.log").read_bytes()
        self.call("cluster", "start", "--replay-only", cwd=worker)
        self.assertEqual((self.directory / "points.log").read_bytes(), first)
        status = json.loads(self.call("cluster", "remote-status", "--connect", f"localhost:{self.work_port}",
                                    "--server-name", "localhost", "--tls", worker, "--job-id", old).stdout)
        self.assertEqual(status["reported_operations"], 321)

    def test_enrollment_credentials_tampering_cannot_publish_a_worker(self):
        self.start_password_cluster()
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(10)
        address = f"localhost:{listener.getsockname()[1]}"
        errors = []
        def corrupt():
            try:
                with listener, listener.accept()[0] as client, socket.create_connection(("localhost", self.join_port), timeout=5) as server:
                    client.settimeout(10)
                    self.send(server, self.receive_raw(client))
                    self.send(client, self.receive_raw(server))  # SPAKE2 response
                    self.send(client, self.receive_raw(server))  # Server confirmation
                    self.send(server, self.receive_raw(client))  # Client confirmation
                    payload = bytearray(self.receive_raw(server))
                    payload[-2] ^= 1
                    self.send(client, payload)
                    self.send(client, self.receive_raw(server))  # Unmodified MAC must fail.
            except Exception as error:
                errors.append(error)
        thread = threading.Thread(target=corrupt)
        thread.start()
        output = self.root / "tampered enrollment"
        try:
            result = self.enroll(output, "--connect", address, ok=False)
            self.assertIn("authentication failed", result.stderr)
            self.assertFalse(output.exists())
        finally:
            thread.join(timeout=15)
        self.assertFalse(thread.is_alive())
        self.assertEqual(errors, [])

    def test_enrollment_retries_busy_coordinator_with_a_fresh_exchange(self):
        self.start_password_cluster()
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(2)
        listener.settimeout(15)
        address = f"localhost:{listener.getsockname()[1]}"
        greetings, errors = [], []
        def busy_then_enroll():
            try:
                with listener:
                    with listener.accept()[0] as client:
                        client.settimeout(10)
                        greetings.append(json.loads(self.receive_raw(client)))
                        self.send(client, b"enrollment-busy/v1")
                    with listener.accept()[0] as client, socket.create_connection(("localhost", self.join_port), timeout=5) as server:
                        client.settimeout(10)
                        raw = self.receive_raw(client)
                        greetings.append(json.loads(raw))
                        self.send(server, raw)
                        self.send(client, self.receive_raw(server))
                        self.send(client, self.receive_raw(server))
                        self.send(server, self.receive_raw(client))
                        self.send(client, self.receive_raw(server))
                        self.send(client, self.receive_raw(server))
            except Exception as error:
                errors.append(error)
        thread = threading.Thread(target=busy_then_enroll)
        thread.start()
        worker = self.root / "retried enrollment"
        try:
            result = self.enroll(worker, "--connect", address)
            self.assertIn("retrying", result.stderr)
            self.assertTrue((worker / "cluster.json").exists())
            self.assertIsNotNone(json.loads(self.call("cluster", "check", cwd=worker).stdout)["job_id"])
        finally:
            thread.join(timeout=15)
        self.assertFalse(thread.is_alive())
        self.assertEqual(errors, [])
        self.assertEqual(len(greetings), 2)
        self.assertEqual(greetings[0]["public_key"], greetings[1]["public_key"])
        self.assertNotEqual(greetings[0]["exchange"], greetings[1]["exchange"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--cuda", action="store_true")
    parser.add_argument("--device", type=int, default=0)
    parser.add_argument("--output-directory", type=Path,
                        help="Keep per-test logs/proofs/state; also contains private test TLS keys")
    args, rest = parser.parse_known_args()
    BINARY = args.binary.resolve(strict=True)
    if args.output_directory is not None:
        OUTPUT_DIR = args.output_directory.resolve()
        OUTPUT_DIR.mkdir(parents=True, exist_ok=False)
        print(f"Keeping test artifacts in {OUTPUT_DIR}", flush=True)
    if args.cuda:
        if args.device < 0:
            parser.error("device must be nonnegative")
        CUDA_DEVICE = args.device
        subprocess.run([str(BINARY), "cuda-devices"], check=True)
        subprocess.run([str(BINARY), "cuda-check", "--device", str(CUDA_DEVICE)], check=True)
    unittest.main(argv=[__file__, *rest])
