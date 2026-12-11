"""Small independent format and failure tests for CUDA-96 checkpoint merging."""

import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from merge_cuda96_checkpoints import A, B, P, SCHEMA, compact, load


SCRIPT = Path(__file__).with_name("merge_cuda96_checkpoints.py")


def add(left, right):
    if left is None:
        return right
    x, y = left
    u, v = right
    if x == u and (y + v) % P == 0:
        return None
    slope = ((3 * x * x + A) * pow(2 * y, -1, P) if x == u
             else (v - y) * pow(u - x, -1, P)) % P
    xx = (slope * slope - x - u) % P
    return xx, (slope * (x - xx) - y) % P


def limbs(value):
    return [(value >> (32 * i)) & 0xFFFFFFFF for i in range(3)]


def checkpoint(path, entries, dp_bits, target="02000000000000000000000002", ops=100):
    snapshot = dict(schema=SCHEMA, curve="ecdlp-96", target=target,
                    seed=17, dp_bits=dp_bits, ops=ops, compute_ms=10,
                    entries=entries)
    path.write_bytes(compact({"snapshot": snapshot,
                              "sha256": hashlib.sha256(compact(snapshot)).hexdigest()}))


class MergeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.first = self.root / "a.json"
        self.second = self.root / "b.json"
        self.out = self.root / "merged.json"
        points = []
        point = (2, 0x6EAAD194BD901851B2F6CFAA)
        for k in range(1, 200):
            if not points and (point[0] * 17 % P) & 3 == 0:
                points.append((k, point))
            elif points and (point[0] * 17 % P) & 15 == 0:
                points.append((k, point))
            point = add(point, (2, 0x6EAAD194BD901851B2F6CFAA))
            if len(points) >= 2:
                break
        self.assertEqual(len(points), 2)
        self.entries = [dict(x=limbs(x * 17 % P), y=limbs(y * 17 % P),
                             a=limbs(k), b=limbs(0)) for k, (x, y) in points]
        checkpoint(self.first, self.entries[:1], 2)
        checkpoint(self.second, self.entries[1:], 4, ops=200)

    def merge(self, *inputs):
        return subprocess.run([sys.executable, str(SCRIPT), "--out", str(self.out),
                               *(str(p) for p in inputs)], capture_output=True, text=True)

    def test_exact_compatible_merge_and_checksum(self):
        result = self.merge(self.first, self.second)
        self.assertEqual(result.returncode, 0, result.stderr)
        snapshot, _ = load(self.out)
        self.assertEqual(snapshot["ops"], 300)
        self.assertEqual(snapshot["compute_ms"], 20)
        self.assertEqual(snapshot["dp_bits"], 2)
        self.assertEqual(snapshot["entries"], self.entries)

    def test_rejects_checksum_tamper_without_output(self):
        envelope = json.loads(self.second.read_bytes())
        envelope["snapshot"]["ops"] += 1
        self.second.write_bytes(compact(envelope))
        self.assertNotEqual(self.merge(self.first, self.second).returncode, 0)
        self.assertFalse(self.out.exists())

    def test_rejects_different_target_and_duplicate_work(self):
        checkpoint(self.second, self.entries[1:], 2,
                   target="03000000000000000000000002")
        self.assertNotEqual(self.merge(self.first, self.second).returncode, 0)
        checkpoint(self.second, self.entries[:1], 2, ops=200)
        self.assertNotEqual(self.merge(self.first, self.second).returncode, 0)
        self.assertFalse(self.out.exists())

    def test_rejects_bad_distinguished_point(self):
        checkpoint(self.second, [dict(self.entries[1], x=limbs(1))], 2)
        self.assertNotEqual(self.merge(self.first, self.second).returncode, 0)
        self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
