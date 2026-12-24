"""Ensure the daily artifact audit rejects omissions and altered site evidence."""

import argparse
import json
from pathlib import Path
import shutil
import tempfile
import unittest

from audit_daily_artifact import audit_artifact


SOURCE = Path(__file__).resolve().parents[1] / "docs/benchmarks/daily-2026-12-23"
SOURCE_24 = Path(__file__).resolve().parents[1] / "docs/benchmarks/daily-2026-12-24"


class DailyArtifactAuditTests(unittest.TestCase):
    binary: Path

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.artifact = Path(self.temp.name) / "artifact"
        shutil.copytree(SOURCE, self.artifact)

    def test_missing_submitted_job_is_rejected(self):
        path = self.artifact / "manifest.json"
        manifest = json.loads(path.read_text(encoding="utf-8"))
        del manifest["folders"]["daily"]["ecdlp-36"]
        path.write_text(json.dumps(manifest), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "manifest does not cover every submitted job"):
            audit_artifact(self.artifact, self.binary)

    def test_altered_public_signature_is_rejected(self):
        path = self.artifact / "published-bundles/3847.json"
        bundle = json.loads(path.read_text(encoding="utf-8"))
        original = bundle["proof"]["signatureHex"]
        bundle["proof"]["signatureHex"] = ("0" if original[0] != "0" else "1") + original[1:]
        path.write_text(json.dumps(bundle), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "public key/signature"):
            audit_artifact(self.artifact, self.binary)

    def test_incomplete_first_blood_claim_is_rejected(self):
        path = self.artifact / "manifest.json"
        manifest = json.loads(path.read_text(encoding="utf-8"))
        manifest["first_blood"].remove("ss-128")
        path.write_text(json.dumps(manifest), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "first-blood set differs"):
            audit_artifact(self.artifact, self.binary)

    def test_false_sprint_backend_is_rejected(self):
        path = self.artifact / "manifest.json"
        manifest = json.loads(path.read_text(encoding="utf-8"))
        manifest["sprint_backends"]["ecdlp-36"] = "cpu"
        path.write_text(json.dumps(manifest), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "sprint method or receipt mismatch"):
            audit_artifact(self.artifact, self.binary)

    def test_altered_public_compute_time_is_rejected(self):
        path = self.artifact / "published-bundles/3847.json"
        bundle = json.loads(path.read_text(encoding="utf-8"))
        bundle["proof"]["computeMsSelfReported"] += 1
        path.write_text(json.dumps(bundle), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "sprint public compute time"):
            audit_artifact(self.artifact, self.binary)

    def test_sprint_proof_compute_time_must_match_public_bundle(self):
        artifact = Path(self.temp.name) / "artifact24"
        shutil.copytree(SOURCE_24, artifact)
        path = artifact / "sprint/small/ecdlp-36-35089012-jgajek.json"
        proof = json.loads(path.read_text(encoding="utf-8"))
        proof["compute_ms"] += 1
        path.write_text(json.dumps(proof), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "sprint public compute time"):
            audit_artifact(artifact, self.binary)

    def test_declared_sprint_proof_archive_must_be_complete(self):
        artifact = Path(self.temp.name) / "artifact24"
        shutil.copytree(SOURCE_24, artifact)
        (artifact / "sprint/ss-68/ss-68-35089012-jgajek.json").unlink()
        with self.assertRaisesRegex(ValueError, "archived sprint proof missing"):
            audit_artifact(artifact, self.binary)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    options, test_args = parser.parse_known_args()
    DailyArtifactAuditTests.binary = options.binary.resolve()
    unittest.main(argv=[__file__, *test_args])
