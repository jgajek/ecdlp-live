import hashlib
import subprocess
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

from release import archive, check_version, check_variant, checksums, tracked_public_notes, tracked_vendor_sources


class ReleaseTests(unittest.TestCase):
    def test_cpu_and_cuda_variants_cannot_be_mislabeled(self):
        check_variant([{"cuda_compiled": False}], "cpu")
        check_variant([{"cuda_compiled": True}], "cuda")
        for catalog, variant in (([], "cpu"), ([{}], "cpu"), ([{"cuda_compiled": False}], "cuda"), ([{"cuda_compiled": True}], "cpu")):
            with self.assertRaises(ValueError):
                check_variant(catalog, variant)

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.write_versions("0.1.0", "0.1.0")

    def write_versions(self, manifest, lock):
        (self.root / "Cargo.toml").write_text(f'[package]\nname = "ecdlp-participant"\nversion = "{manifest}"\n', encoding="utf-8")
        (self.root / "Cargo.lock").write_text(f'version = 4\n[[package]]\nname = "ecdlp-participant"\nversion = "{lock}"\n', encoding="utf-8")

    def test_matching_stable_and_prerelease_versions(self):
        self.assertEqual(check_version(self.root, "v0.1.0"), "0.1.0")
        self.write_versions("0.2.0-rc.1", "0.2.0-rc.1")
        self.assertEqual(check_version(self.root, "v0.2.0-rc.1"), "0.2.0-rc.1")

    def test_malformed_or_mismatched_tags_fail(self):
        for tag in ("0.1.0", "v01.1.0", "v0.1", "v0.1.0-rc.01", "v0.1.1", "v0.1.0;exit", "v0.1.0+metadata"):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                check_version(self.root, tag)
        self.write_versions("0.1.0", "0.0.9")
        with self.assertRaises(ValueError):
            check_version(self.root, "v0.1.0")

    def test_archives_include_only_supplied_files_and_preserve_unix_executable(self):
        files = {"ecdlp": b"binary", "README.md": b"instructions"}
        tar_path = self.root / "test.tar.gz"
        archive(tar_path, "package", files, False)
        with tarfile.open(tar_path) as bundle:
            self.assertEqual(set(bundle.getnames()), {"package/ecdlp", "package/README.md"})
            self.assertEqual(bundle.getmember("package/ecdlp").mode, 0o755)
            self.assertEqual(bundle.extractfile("package/ecdlp").read(), b"binary")
        zip_path = self.root / "test.zip"
        archive(zip_path, "package", files, True)
        with zipfile.ZipFile(zip_path) as bundle:
            self.assertEqual(bundle.read("package/ecdlp"), b"binary")
        with self.assertRaises(ValueError):
            archive(zip_path, "package", files, True)

    def test_checksums_match_bytes_and_ignore_other_files(self):
        (self.root / "a.zip").write_bytes(b"first")
        (self.root / "b.tar.gz").write_bytes(b"second")
        (self.root / "private.log").write_text("excluded", encoding="utf-8")
        checksums(self.root)
        lines = (self.root / "SHA256SUMS").read_text(encoding="utf-8").splitlines()
        self.assertEqual(lines, [f'{hashlib.sha256(b"first").hexdigest()}  a.zip', f'{hashlib.sha256(b"second").hexdigest()}  b.tar.gz'])

    def test_empty_asset_directory_is_rejected(self):
        with self.assertRaises(ValueError):
            checksums(self.root)

    def test_tracked_release_notes_include_headline_benchmark_records(self):
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        tracked = {
            "docs/releases/v0.7.9.md": b"release notes",
            "docs/benchmarks-2026-12-10-v0.7.8.md": b"headline benchmark",
            "docs/benchmarks/cpu-2026-12-10/results.json": b"verified results",
            "docs/validation-precomp-block-inv-2026-12-25/summary.json": b"signed control",
        }
        for name, data in tracked.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        (self.root / "docs/benchmarks-draft.md").write_bytes(b"untracked draft")
        subprocess.run(["git", "add", "--", *tracked], cwd=self.root, check=True)
        self.assertEqual(tracked_public_notes(self.root), tracked)

    def test_vendor_source_package_preserves_license_credit_and_tracked_files(self):
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        tracked = {
            "third_party/gevermann/LICENSE": b"MIT license\n",
            "third_party/gevermann/README.md": b"Contributor credit\n",
            "third_party/gevermann/char3/solver.cpp": b"Native solver\n",
        }
        for name, data in tracked.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        (self.root / "third_party/gevermann/char3/untracked.tmp").write_bytes(b"draft")
        subprocess.run(["git", "add", "--", *tracked], cwd=self.root, check=True)
        self.assertEqual(tracked_vendor_sources(self.root), tracked)
        (self.root / "third_party/gevermann/LICENSE").unlink()
        with self.assertRaises(FileNotFoundError):
            tracked_vendor_sources(self.root)


if __name__ == "__main__":
    unittest.main()
