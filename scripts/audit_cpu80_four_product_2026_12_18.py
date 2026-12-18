"""Audit the complete signed ECDLP-80 four-product CPU comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
CANDIDATE = ROOT / "docs/benchmarks/cpu80-four-product-2026-12-17"
BASELINE = ROOT / "docs/benchmarks/cpu80-twofold-batch512-2026-12-18"
OUTPUT = CANDIDATE / "audited-result.json"
SOURCE_COMMIT = "011eb4510c5c91119ebba76297c8a899c8a06db3"
SOURCE_SHA256 = "fc722685e6831bd3ac60c79f3e06ff637d49ecb7989b7d73bac86d2d5b057130"
BINARY_SHA256 = "88ecf6da1117f5af460e0b7d8adb9c045c8d139a9adf2eface5f1aae1abf5d56"
BEACON_SHA256 = "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080"
EVIDENCE_SHA256 = {
    "proof.json": "c1553ab53dfe428a2b47fc3e6b90b052f91cab300b6994f7a50f908448d044cc",
    "collector-result.json": "b9d16fa55712f6a4ac02150bfa1295a0e99e0343fff6e6f4eea7c18068250d09",
    "solve.stderr.log": "6ea9a6b42307ec625efe7a910579196f549340add2af6a06052749bbd1a9076c",
    "solve.stdout.log": "bdfaa694c3b326ffcea29869b3972945780ab69e60df7c241c6880d6eafe767a",
    "verify.stdout.log": "6c3ac1063ec85dbe6b6cde88a5a498774bf0543751be8437d62b918918500546",
}
BASELINE_SHA256 = {
    "proof.json": "bc54429967aef029b1da27320c5de607a2ed446940f7b33e03b4e6b59e25e84a",
    "collector-result.json": "3bb34275fe14940557f4813fbca449e3b15d3535489410f66b580d9e3093d200",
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
    checked_files(BASELINE, BASELINE_SHA256)
    proof, result = load(CANDIDATE / "proof.json"), load(CANDIDATE / "collector-result.json")
    control, control_result = load(BASELINE / "proof.json"), load(BASELINE / "collector-result.json")
    if not (
        result["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and result["status"] == "verified-native"
        and result["binary_version"] == "ecdlp 0.7.53"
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
    for field in ("beacon", "public_key_compressed", "message", "signature_hex", "engine_revision"):
        if proof[field] != control[field]:
            raise ValueError(f"signed target differs from 512-step control: {field}")
    audit(proof)
    audit(control)
    subprocess.run([str(verifier), "verify", str(CANDIDATE / "proof.json")], check=True, capture_output=True)
    baseline_rate = control["total_ops"] / control_result["solve_wall_seconds"]
    candidate_rate = proof["total_ops"] / result["solve_wall_seconds"]
    return {
        "machine": "Windows 11 x64, i9-14900K; RTX 4090 searching BN-96 then ECDLP-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "candidate_source_commit": SOURCE_COMMIT,
        "candidate_source_archive_sha256": SOURCE_SHA256,
        "candidate_binary_sha256": BINARY_SHA256,
        "candidate_evidence_sha256": EVIDENCE_SHA256,
        "baseline_512": {
            "wall_seconds": control_result["solve_wall_seconds"],
            "operations": control["total_ops"],
            "operations_per_second": round(baseline_rate, 3),
        },
        "four_product": {
            "wall_seconds": result["solve_wall_seconds"],
            "operations": proof["total_ops"],
            "operations_per_second": round(candidate_rate, 3),
        },
        "change_vs_512_percent": round(100 * (candidate_rate / baseline_rate - 1), 3),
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
        raise ValueError("four-product audit differs from exact signed evidence")
    print(f"Audited signed CPU80 four-product proof; rate change {data['change_vs_512_percent']:.3f}%")


if __name__ == "__main__":
    main()
