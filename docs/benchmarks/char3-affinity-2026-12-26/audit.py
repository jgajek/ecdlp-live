"""Audit complete signed Char3 CPU-affinity comparisons on the RTX workstation."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parent
ANCHOR = ROOT.parent / "char3-parallel-2026-12-26"
ROUND = 35146612
HANDLE = "jgajek"
HASHES = {
    "97-low-only-a-char3-163.json": "2c1deda169b1fb1ef2d18a3c5249fde95abe164e86df59f90ffb519b0d02f16c",
    "97-low-only-a-char3-97.json": "fe59c06f518ed4ab944f765fb27fa2e851418ff82c819d1ec5a7f53544ccd47e",
    "97-low-only-b-char3-163.json": "5077428845c2a8c3c38e39f3ea4296d97f01833bb57e12e12db9e41a8b4e4b92",
    "97-low-only-b-char3-97.json": "8ce4448a0d14e23a015eb292d40a742fdee26ed14630ea86aa43811d07be332e",
    "97-low-only-c-char3-163.json": "646417e9eb8780faf150f45a279b4eacdfbbb9015a0f35cfd927bbfe720ff0fe",
    "97-low-only-c-char3-97.json": "f99f80af396b4d47657a6a83620ae0004df9eb8024e9acdc74176f6f3d771685",
    "control-a-char3-163.json": "5e8c7d46fd685e6cd9aa03e912a4e7bcf983a4593000737aade8915c5bdf92b5",
    "control-a-char3-97.json": "8342b5bc8e764324cb89c24c7af13499526e08f06566d4a2af9fa3377389111f",
    "control-b-char3-163.json": "1607f526718d2ede39f6184e973dddb7ab595fc5f31c8ffdda724af7d6f1e122",
    "control-b-char3-97.json": "ef9a38eddfb5b459a6e54990cd69c3ac5bbcfe22d5d13ad87627c3bc8d5f544d",
}
EXPECTED_MS = {
    "control-a": (5560, 16563),
    "97-low-only-a": (4422, 17797),
    "97-low-only-b": (4373, 18684),
    "97-low-only-c": (4405, 17779),
    "control-b": (5641, 16818),
}
ANCHOR_HASHES = {
    "char3-97": "879578fe805682704b0f57751d6f9b7e1ff0dd27135b95b0bb5a35445c883443",
    "char3-163": "aa4a609273f1c42565c47ab9d6d68b36c48cf53697c5ba76cda39a4b15e56c6f",
}


def checked(path: Path, digest: str) -> dict:
    raw = path.read_bytes()
    assert hashlib.sha256(raw).hexdigest() == digest, f"{path.name}: digest"
    return json.loads(raw.decode("utf-8-sig"))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    binary = parser.parse_args().binary.resolve()
    anchors = {
        curve: checked(ANCHOR / f"live-{curve}.json", digest)
        for curve, digest in ANCHOR_HASHES.items()
    }
    for label, times in EXPECTED_MS.items():
        for curve, expected_ms in zip(("char3-97", "char3-163"), times):
            name = f"{label}-{curve}.json"
            proof = checked(ROOT / name, HASHES[name])
            anchor = anchors[curve]
            assert proof["curve_id"] == curve and proof["handle"] == HANDLE
            assert proof["beacon"]["round"] == ROUND
            for key in ("beacon", "public_key_compressed", "message",
                        "signature_hex", "engine_revision"):
                assert proof[key] == anchor[key], f"{name}: {key}"
            assert proof["threads"] == 16 and proof["compute_ms"] == expected_ms
            assert proof["engine_revision"].endswith("+char3-qpa-gevermann-7f046cb-v1")
            subprocess.run([str(binary), "verify", str(ROOT / name)],
                           check=True, capture_output=True)
    print("Ten complete same-target signed proofs verified; no historical resubmissions")


if __name__ == "__main__":
    main()
