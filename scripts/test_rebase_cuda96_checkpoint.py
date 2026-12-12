"""Check that CUDA-96 checkpoint rebasing preserves exact recoverable state."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from merge_cuda96_checkpoints import P, load
from rebase_cuda96_checkpoint import rebase
from test_merge_cuda96_checkpoints import add, checkpoint, limbs


class RebaseTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "source.json"
        self.output = self.root / "rebased.json"
        generator = (2, 0x6EAAD194BD901851B2F6CFAA)
        point = generator
        entries = {}
        for scalar in range(1, 200):
            x, y = point
            low_bits = (x * 17 % P) & 15
            residue = 0 if low_bits == 0 else 2 if low_bits & 3 == 2 else None
            if residue is not None and residue not in entries:
                entries[residue] = dict(x=limbs(x * 17 % P),
                                        y=limbs(y * 17 % P),
                                        a=limbs(scalar), b=limbs(0))
            if len(entries) == 2:
                break
            point = add(point, generator)
        self.entries = [entries[2], entries[0]]
        checkpoint(self.source, self.entries, 1, ops=12345)

    def test_retains_only_stronger_distinguished_points_and_counters(self):
        result = rebase(self.source, self.output, 4)
        original, original_hash = load(self.source)
        rebased, digest = load(self.output)
        self.assertEqual(result["source_sha256"], original_hash)
        self.assertEqual(result["sha256"], digest)
        self.assertEqual(rebased["entries"], self.entries[1:])
        self.assertEqual(rebased["dp_bits"], 4)
        for key in ("target", "seed", "ops", "compute_ms", "schema", "curve"):
            self.assertEqual(rebased[key], original[key])
        self.assertEqual(result["source_entries"], 2)
        self.assertEqual(result["retained_entries"], 1)

    def test_rejects_tamper_and_never_overwrites_source(self):
        envelope = json.loads(self.source.read_bytes())
        envelope["snapshot"]["ops"] += 1
        self.source.write_text(json.dumps(envelope), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            rebase(self.source, self.output, 4)
        self.assertFalse(self.output.exists())

    def test_rejects_no_op_invalid_point_and_existing_destination(self):
        with self.assertRaisesRegex(ValueError, "higher"):
            rebase(self.source, self.output, 1)
        with self.assertRaisesRegex(ValueError, "at most 30"):
            rebase(self.source, self.output, 31)
        checkpoint(self.source, self.entries[:1], 1)
        with self.assertRaisesRegex(ValueError, "retained no points"):
            rebase(self.source, self.output, 4)
        checkpoint(self.source, self.entries, 1)
        self.output.write_text("existing", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "new path"):
            rebase(self.source, self.output, 4)

    def test_rejects_duplicate_point(self):
        checkpoint(self.source, self.entries + self.entries[:1], 1)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            rebase(self.source, self.output, 4)

    @unittest.skipUnless(os.environ.get("ECDLP_CUDA_BINARY"), "set ECDLP_CUDA_BINARY for native comparison")
    def test_native_and_independent_converters_agree(self):
        native_output = self.root / "native.json"
        result = subprocess.run([os.environ["ECDLP_CUDA_BINARY"], "cuda-rebase",
                                 str(self.source), "--out", str(native_output),
                                 "--dp-bits", "4"], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        native_report = json.loads(result.stdout)
        independent_report = rebase(self.source, self.output, 4)
        native, native_digest = load(native_output)
        independent, independent_digest = load(self.output)
        self.assertEqual(native, independent)
        self.assertEqual(native_digest, independent_digest)
        self.assertEqual(native_report["sha256"], independent_report["sha256"])


if __name__ == "__main__":
    unittest.main()
