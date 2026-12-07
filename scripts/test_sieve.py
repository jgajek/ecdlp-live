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
from audit_polynomial import audit as audit_polynomial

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

    def filter_stats(self, result):
        lines = [s.removeprefix("Sparse filter: ") for s in result.stderr.splitlines()
                 if s.startswith("Sparse filter: ")]
        self.assertEqual(len(lines), 1, result.stderr)
        return json.loads(lines[0])

    def test_filter_eliminates_a_sparse_solve_and_lifts_the_unique_original_answer(self):
        n = 512
        rows = [[(i, 2), (i, 7), (i, -7)] + ([(i+1, -1)] if i+1 < n else []) for i in range(n)]
        rhs = [format(i if i+1 < n else 2*n, "x") for i in range(n)]
        system = self.save(n, rows, rhs)
        self.linear()
        original = self.certificate.read_bytes()
        self.certificate = self.root / "filtered.json"
        result = self.linear("solve", "--filter")
        self.assertEqual(self.independent(system), list(range(1, n+1)))
        filtered = json.loads(self.certificate.read_text(encoding="utf-8"))
        self.assertEqual(filtered["vector"], json.loads(original)["vector"])
        self.assertEqual(filtered["system_sha256"], json.loads(original)["system_sha256"])
        self.assertEqual(filtered["attempts"], 0)
        self.assertEqual(filtered["matrix_applications"], 1)
        stats = self.filter_stats(result)
        self.assertTrue(stats["used"])
        self.assertEqual(stats["core_columns"], 0)
        self.assertEqual(stats["core_rows"], 0)
        self.assertEqual(stats["singletons"], n)
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)

    def test_filtered_rectangular_kernel_reconstructs_modular_pivot_divisions(self):
        n = 128
        system = self.save(n, [[(i, 2), (i+1, -3)] for i in range(n-1)])
        result = self.linear("kernel", "--filter")
        self.independent(system)
        stats = self.filter_stats(result)
        self.assertEqual(stats["free_columns"], 1)
        self.assertEqual(stats["core_columns"], 0)
        self.call("sieve", "verify-linear", "--system", self.system, "--certificate", self.certificate)

    def test_filtered_affine_systems_reject_contradictions_and_preserve_rectangular_cores(self):
        system = self.save(2, [[(0, 1), (1, 2)], [(0, 2), (1, 4)]], ["5", "a"])
        self.linear("solve", "--filter")
        self.independent(system)
        self.certificate = self.root / "fallback.json"
        system = self.save(4, [[(0, 1), (1, 1)], [(0, 1), (1, 2)], [(0, 2), (1, 3)], []],
                           ["3", "5", "8", "0"])
        result = self.linear("solve", "--filter")
        self.independent(system)
        stats = self.filter_stats(result)
        self.assertFalse(stats["used"])
        self.assertEqual((stats["core_rows"], stats["core_columns"]), (3, 2))
        self.certificate = self.root / "contradiction.json"
        self.save(2, [[(0, 1), (1, 2)], [(0, 2), (1, 4)]], ["5", "b"])
        result = self.linear("solve", "--filter", ok=False)
        self.assertIn("inconsistent zero row", result.stderr)
        self.assertFalse(self.certificate.exists())
        self.save(2, [[(0, 1)], [(1, 1)]])
        result = self.linear("kernel", "--filter", ok=False)
        self.assertIn("trivial kernel", result.stderr)
        self.assertFalse(self.certificate.exists())

    def test_filtered_unfinished_core_honors_the_same_deadline(self):
        n = 10000
        self.save(n, [[(i, 3), ((i+1) % n, -1), ((i+2) % n, -1)] for i in range(n)], ["1"]*n)
        start = time.monotonic()
        result = self.linear("solve", "--filter", "--seconds", "1", ok=False)
        self.assertIn("stopped before a verified result", result.stderr)
        self.assertLess(time.monotonic()-start, 10)
        self.assertFalse(self.certificate.exists())

    def test_native_polynomial_selection_is_independently_verified_for_every_ss_curve(self):
        fixture = ROOT / "fixtures/sieve-fp2-ss128.json"
        self.call("sieve", "verify-fp2", fixture)
        self.assertTrue(audit_polynomial(json.loads(fixture.read_text(encoding="utf-8")))["valid"])
        for curve in ("ss-36", "ss-52", "ss-128"):
            path = self.root / (curve+".json")
            self.call("sieve", "select-fp2", "--curve", curve, "--out", path)
            certificate = json.loads(path.read_text(encoding="utf-8"))
            report = audit_polynomial(certificate)
            self.assertEqual(report["curve"], curve)
            self.assertLessEqual(report["maximum_coefficient_bits"], (report["characteristic_bits"]+1)//2+1)
            self.call("sieve", "verify-fp2", path)
            original = path.read_bytes()
            self.call("sieve", "select-fp2", "--curve", curve, "--out", path, ok=False)
            self.assertEqual(path.read_bytes(), original)
            self.call("verify", path, ok=False)

    def test_polynomial_invariants_unknown_fields_and_unsupported_curves_fail_closed(self):
        path = self.root / "polynomial.json"
        self.call("sieve", "select-fp2", "--out", path)
        original = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(original["curve"], "ss-128")
        for pointer, value in [("schema", "future"), ("method", "future"), ("curve", "ss-52"),
                               ("characteristic", "3"), ("subgroup_order", "1"),
                               ("quadratic_constant", 1), ("sqrt_2c", "0"), ("resultant", "1"),
                               ("f/0", "2"), ("g/1", "0"), ("common_factor/1", "1"),
                               ("lattice_basis/0/1", "0"), ("root_in_pairing_field/1", "0"),
                               ("unknown", "value")]:
            changed = json.loads(json.dumps(original))
            parts = pointer.split("/")
            target = changed
            for part in parts[:-1]:
                target = target[int(part)] if isinstance(target, list) else target[part]
            target[int(parts[-1]) if isinstance(target, list) else parts[-1]] = value
            path.write_text(json.dumps(changed), encoding="utf-8")
            self.call("sieve", "verify-fp2", path, ok=False)
            with self.assertRaises(ValueError):
                audit_polynomial(changed)
        for curve in ("ecdlp-80", "bn254", "bls12-381"):
            destination = self.root / (curve+".json")
            self.call("sieve", "select-fp2", "--curve", curve, "--out", destination, ok=False)
            self.assertFalse(destination.exists())
        path.write_bytes(b" "*65537)
        self.call("sieve", "verify-fp2", path, ok=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args, rest = parser.parse_known_args()
    BINARY = args.binary.resolve(strict=True)
    unittest.main(argv=[__file__, *rest])
