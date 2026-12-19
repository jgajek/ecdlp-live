"""Audit the complete signed ECDLP-80 four-product/1024-step CPU solve."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
CANDIDATE = ROOT / "docs/benchmarks/cpu80-four-product-batch1024-2026-12-17"
CONTROL_512 = ROOT / "docs/benchmarks/cpu80-four-product-2026-12-17"
CONTROL_1024 = ROOT / "docs/benchmarks/cpu80-batch1024-2026-12-17"
OUTPUT = CANDIDATE / "audited-result.json"
SOURCE_COMMIT = "b298b6baf3ebbe2884fbfbee320abf8d84e65304"
SOURCE_SHA256 = "15c6bf4bcf3726095ce8e3c890dc9d004f3552bfedead1d63e413d9bf10c0d66"
BINARY_SHA256 = "992b581406b7c24902d355fd049b5873642ffb6de38fe9ada64d32e8e3eaff42"
BEACON_SHA256 = "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080"
EVIDENCE_SHA256 = {
    "proof.json": "75ebaaa34a09b1b72afb9ab5b88d8054bd85ad7eaaa18a8f7765d58a1dd8caea",
    "collector-result.json": "0c36fab68098ad8d42ca25ab1a7f777175bb0a7aaec6bf98a772c66277d0519a",
    "solve.stderr.log": "010491241e45d363ef883ea563eaefb8e219289bff9ed4ecf6e444e03a3bc14b",
    "solve.stdout.log": "eefeecf491f4bca3d79d725be01a8115afd8578318cddc1e98f6c60667a42fc1",
    "verify.stdout.log": "6c3ac1063ec85dbe6b6cde88a5a498774bf0543751be8437d62b918918500546",
}
CONTROLS_SHA256 = {
    "four_product_512": {
        "proof.json": "c1553ab53dfe428a2b47fc3e6b90b052f91cab300b6994f7a50f908448d044cc",
        "collector-result.json": "b9d16fa55712f6a4ac02150bfa1295a0e99e0343fff6e6f4eea7c18068250d09",
    },
    "twofold_1024": {
        "proof.json": "59a3c23acee8ea94f556919e8047e8a75f97fff51318d4837fa2ca1ffab98b99",
        "collector-result.json": "7e9eec2aefce94916a0f80ed3a1c836e7d9567dcee0eb495498806d3839c3e66",
    },
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def checked_files(directory, expected):
    for name, value in expected.items():
        if digest(directory / name) != value:
            raise ValueError(f"archived evidence hash mismatch: {directory / name}")


def report(verifier, candidate_binary=None, source=None):
    if candidate_binary is not None and digest(candidate_binary) != BINARY_SHA256:
        raise ValueError("candidate binary hash mismatch")
    if source is not None and digest(source) != SOURCE_SHA256:
        raise ValueError("candidate source archive hash mismatch")
    checked_files(CANDIDATE, EVIDENCE_SHA256)
    checked_files(CONTROL_512, CONTROLS_SHA256["four_product_512"])
    checked_files(CONTROL_1024, CONTROLS_SHA256["twofold_1024"])
    proof = load(CANDIDATE / "proof.json")
    result = load(CANDIDATE / "collector-result.json")
    controls = {
        "four_product_512": (
            load(CONTROL_512 / "proof.json"),
            load(CONTROL_512 / "collector-result.json"),
        ),
        "twofold_1024": (
            load(CONTROL_1024 / "proof.json"),
            load(CONTROL_1024 / "collector-result.json"),
        ),
    }
    if not (
        result["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and result["status"] == "verified-native"
        and result["binary_version"] == "ecdlp 0.7.54"
        and result["binary_sha256"] == BINARY_SHA256
        and result["beacon_sha256"] == BEACON_SHA256
        and result["date"] == "2026-12-17"
        and result["round"] == proof["beacon"]["round"] == 34887412
        and result["curve"] == proof["curve_id"] == "ecdlp-80"
        and result["handle"] == proof["handle"] == "jgajek"
        and result["backend"] == "word-seeded-negation"
        and result["threads"] == proof["threads"] == 24
        and result["seconds_budget"] == 43200
        and result["proof"] == "proof.json"
        and result["proof_sha256"] == EVIDENCE_SHA256["proof.json"]
        and result["reported_compute_ms"] == proof["compute_ms"]
        and result["solve_wall_seconds"] >= proof["compute_ms"] / 1000
        and proof["total_ops"] > 0
    ):
        raise ValueError("incomplete or mismatched signed solve")
    audit(proof)
    subprocess.run(
        [str(verifier), "verify", str(CANDIDATE / "proof.json")],
        check=True, capture_output=True,
    )
    candidate_rate = proof["total_ops"] / result["solve_wall_seconds"]
    comparisons = {}
    for name, (control, control_result) in controls.items():
        for field in ("beacon", "public_key_compressed", "message", "signature_hex", "engine_revision"):
            if proof[field] != control[field]:
                raise ValueError(f"signed target differs from {name}: {field}")
        audit(control)
        control_rate = control["total_ops"] / control_result["solve_wall_seconds"]
        comparisons[name] = {
            "wall_seconds": control_result["solve_wall_seconds"],
            "operations": control["total_ops"],
            "operations_per_second": round(control_rate, 3),
            "candidate_rate_change_percent": round(100 * (candidate_rate / control_rate - 1), 3),
        }
    return {
        "machine": "Windows 11 x64, i9-14900K; RTX 4090 concurrently searching BN-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "candidate_source_commit": SOURCE_COMMIT,
        "candidate_source_archive_sha256": SOURCE_SHA256,
        "candidate_binary_sha256": BINARY_SHA256,
        "candidate_evidence_sha256": EVIDENCE_SHA256,
        "candidate": {
            "wall_seconds": result["solve_wall_seconds"],
            "operations": proof["total_ops"],
            "operations_per_second": round(candidate_rate, 3),
        },
        "controls": comparisons,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True, help="Trusted native proof verifier")
    parser.add_argument("--candidate-binary", type=Path, help="Optional exact candidate executable to hash")
    parser.add_argument("--source", type=Path, help="Optional candidate source ZIP to hash")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    data = report(
        args.binary.resolve(),
        args.candidate_binary.resolve() if args.candidate_binary else None,
        args.source.resolve() if args.source else None,
    )
    if args.write:
        OUTPUT.write_bytes((json.dumps(data, indent=2) + "\n").encode("utf-8"))
    elif load(OUTPUT) != data:
        raise ValueError("combined CPU80 audit differs from signed evidence")
    print("Audited signed CPU80 four-product/1024 proof against both controls")


if __name__ == "__main__":
    main()
