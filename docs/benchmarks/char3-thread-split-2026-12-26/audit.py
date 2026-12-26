"""Audit complete signed Char3 CPU thread-allocation comparisons."""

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
    "8-24-a-char3-163.json": "61a428ddb4381964d628c375f83ebb678d7aa2e6cfdeec685e4f1d81ab85f73a",
    "8-24-a-char3-97.json": "dd5ccb72302a0e9801b0f9c36425c3ae7d4c191a64f9a285f6000dde610815f5",
    "8-24-b-char3-163.json": "a4ed02c9e7355915d87d4910b6109f3a0f687bea8ab66844e63db9a0b867ac92",
    "8-24-b-char3-97.json": "bf5951666f01c52470aaa33519e0eac80422340b5cbbc0d510e1c8c46a5c8237",
    "8-24-c-char3-163.json": "8df9ee99a0f949c388bf4cea6bbdb5390df4f8055626d39b561df85b284957fc",
    "8-24-c-char3-97.json": "9851298aea83b9c23064a5821df96e39f1a065ab9906c7399f74a4bdeb61ec37",
    "control-a-char3-163.json": "5221ed315cf7e1124a9f31248692a6aabfb2d7505db9827b7cb11cae97a17c0d",
    "control-a-char3-97.json": "59f5ad5de0fa0c7c97cfd5fc111f74597a9b7fa5543f7c199d87c51c53c5d900",
    "control-b-char3-163.json": "bfb9402aaa5a2838be914500b7b3bd7d5e51c4b3666150ae62035f489e763c29",
    "control-b-char3-97.json": "59193c7f444960d38799a3bc65b32f29f5cb87c315745e9e1a41bf0ea4acb7ed",
}
EXPECTED_MS = {
    "control-a": (5522, 16346),
    "8-24-a": (15262, 16583),
    "8-24-b": (13716, 16547),
    "8-24-c": (13021, 16612),
    "control-b": (5808, 16425),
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
            expected_threads = 16 if label.startswith("control") else (8 if curve == "char3-97" else 24)
            assert proof["threads"] == expected_threads
            assert proof["compute_ms"] == expected_ms
            assert proof["engine_revision"].endswith("+char3-qpa-gevermann-7f046cb-v1")
            subprocess.run([str(binary), "verify", str(ROOT / name)],
                           check=True, capture_output=True)
    print("Ten complete same-target signed proofs verified; no historical resubmissions")


if __name__ == "__main__":
    main()
