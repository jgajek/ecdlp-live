"""Exercise native sieve linear algebra and independently check its certificates.

This tests a building block, not a complete NFS discrete-logarithm solver.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
BINARY = None
# Published ss-128 subgroup order, pinned in the upstream curve parameters.
ORDER = int("247a1c7db39dc08c77cff318b5bbe2a7", 16)


class SieveTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="ecdlp sieve '")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.system = self.root / "system.json"
        self.certificate = self.root / "certificate.json"

    def call(self, *args, ok=True, timeout=30):
        result = subprocess.run([str(BINARY), *map(str, args)], capture_output=True,
                                text=True, encoding="utf-8", timeout=timeout)
        self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
        return result

    def save(self, columns, rows, rhs=None):
        system = dict(schema="ecdlp-participant/sieve-linear-system/v1", curve="ss-128",
                      columns=columns, rows=rows, rhs=rhs)
        self.system.write_text(json.dumps(system), encoding="utf-8")
        return system

    def linear(self, mode="solve", *extra, ok=True):
        return self.call("sieve", "linear", "--system", self.system, "--out", self.certificate,
                         "--mode", mode, *extra, ok=ok)

    def independent(self, system):
        cert = json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertEqual(cert["schema"], "ecdlp-participant/sieve-linear-certificate/v1")
        digest = hashlib.sha256(json.dumps(system, separators=(",", ":")).encode()).hexdigest()
        self.assertEqual(cert["system_sha256"], digest)
        self.assertEqual(cert["curve"], system["curve"])
        vector = [int(s, 16) for s in cert["vector"]]
        self.assertEqual(len(vector), system["columns"])
        self.assertTrue(all(0 <= x < ORDER for x in vector))
        if cert["mode"] == "kernel":
            self.assertTrue(any(vector))
            rhs = [0]*len(system["rows"])
        else:
            rhs = [int(s, 16) for s in system["rhs"]]
        self.assertEqual([sum(vector[j]*c for j, c in row) % ORDER for row in system["rows"]], rhs)
        return vector

    def test_fixture_certificate_tampering_and_immutable_output(self):
        self.system.write_bytes((ROOT / "fixtures/sieve-linear-ss128.json").read_bytes())
        system = json.loads(self.system.read_text(encoding="utf-8"))
        self.linear()
        self.assertEqual(self.independent(system), [2, 3, 5, 7])
        original = self.certificate.read_bytes()
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)
        self.linear(ok=False)
        self.assertEqual(self.certificate.read_bytes(), original)
        for field, value in [("vector", ["0"]*4), ("vector", ["0"]), ("system_sha256", "00"*32),
                             ("curve", "ecdlp-80"), ("schema", "future")]:
            altered = json.loads(original)
            altered[field] = value
            self.certificate.write_text(json.dumps(altered), encoding="utf-8")
            self.call("sieve", "verify-linear", "--system", self.system,
                      "--certificate", self.certificate, ok=False)
        self.certificate.write_bytes(original)
        system["rows"][0][0][1] += 1
        self.system.write_text(json.dumps(system), encoding="utf-8")
        self.call("sieve", "verify-linear", "--system", self.system,
                  "--certificate", self.certificate, ok=False)
        # It cannot be mistaken for the participant proof schema.
        self.call("verify", self.certificate, ok=False)

    def test_scaled_sparse_solve_has_the_known_unique_solution(self):
        n = 512
        rows = [[(i, 2), (i, 7), (i, -7)] + ([(i+1, -1)] if i+1 < n else []) for i in range(n)]
        rhs = [format(i if i+1 < n else 2*n, "x") for i in range(n)]
        system = self.save(n, rows, rhs)
        self.linear()
        self.assertEqual(self.independent(system), list(range(1, n+1)))
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)

    def test_rectangular_kernel_and_zero_vector_rejection(self):
        n = 64
        rows = [[(i, 1), (i+1, -1)] for i in range(n-1)]
        system = self.save(n, rows)
        self.linear("kernel")
        vector = self.independent(system)
        self.assertEqual(len(set(vector)), 1)
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)
        certificate = json.loads(self.certificate.read_text(encoding="utf-8"))
        certificate["vector"] = ["0"]*n
        self.certificate.write_text(json.dumps(certificate), encoding="utf-8")
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate, ok=False)

    def test_invalid_system_and_exhaustion_write_nothing(self):
        original = dict(schema="ecdlp-participant/sieve-linear-system/v1", curve="ss-128",
                        columns=2, rows=[[[0, 1]], [[1, 1]]], rhs=["1", "2"])
        for field, value in [("schema", "future"), ("columns", 100001),
                             ("rows", [[[2, 1]], []]), ("rhs", ["01", "2"]),
                             ("rhs", [format(ORDER, "x"), "2"]), ("rhs", ["1"])]:
            bad = original | {field: value}
            self.system.write_text(json.dumps(bad), encoding="utf-8")
            self.linear(ok=False)
            self.assertFalse(self.certificate.exists())
        self.save(2, [[], []], ["1", "0"])
        result = self.linear("solve", "--attempts", "2", ok=False)
        self.assertIn("does not prove inconsistency", result.stderr)
        self.assertFalse(self.certificate.exists())
        self.save(2, [[(0, 1)], [(1, 1)]])
        self.linear("kernel", "--attempts", "2", ok=False)
        self.assertFalse(self.certificate.exists())

    def test_deadline_stops_an_unfinished_computation_without_a_certificate(self):
        n = 10000
        self.save(n, [[(i, 2)] + ([(i+1, -1)] if i+1 < n else []) for i in range(n)],
                  [format(i if i+1 < n else 2*n, "x") for i in range(n)])
        start = time.monotonic()
        result = self.linear("solve", "--seconds", "1", ok=False)
        self.assertIn("stopped before a verified result", result.stderr)
        self.assertLess(time.monotonic()-start, 10)
        self.assertFalse(self.certificate.exists())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args, rest = parser.parse_known_args()
    BINARY = args.binary.resolve(strict=True)
    unittest.main(argv=[__file__, *rest])
