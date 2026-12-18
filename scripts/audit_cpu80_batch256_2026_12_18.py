"""Audit the complete signed ECDLP-80 batch-256 CPU comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "docs/benchmarks/cpu80-compact-history-2026-12-18"
CANDIDATE = ROOT / "docs/benchmarks/cpu80-batch256-2026-12-18"
OUTPUT = CANDIDATE / "audited-result.json"
EXPECTED_BINARY = "d339d42a9f628980ea2645125ea49bed434a723862b12a592dbc47dccce700ff"
EXPECTED_PROOF = "d0bf66ac8462c0125d4ebda16996c45a16611f5247bd21dd815d935248218c1e"
EXPECTED_PATCH = "3b4c4b66eaff3faac473899bc949b2f375abb2230f548567a8b4914d0f43dbd3"
EXPECTED_REPORT = "8f193934e48feb28da15004bc465ff0ea10686b952f1d60410d49c3ffb7246cc"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def load(folder, report_name, binary_sha, proof_sha, seconds, verifier):
    report_bytes = (folder / report_name).read_bytes()
    report = json.loads(report_bytes.decode("utf-8-sig"))
    proof_bytes = (folder / "proof.json").read_bytes()
    proof = json.loads(proof_bytes.decode("utf-8-sig"))
    if not (
        report["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and report["status"] == "verified-native"
        and report["curve"] == proof["curve_id"] == "ecdlp-80"
        and report["date"] == "2026-12-17"
        and report["round"] == proof["beacon"]["round"] == 34887412
        and report["handle"] == proof["handle"] == "jgajek"
        and report["backend"] == "word-seeded-negation"
        and report["threads"] == proof["threads"] == 24
        and report["seconds_budget"] == seconds
        and report["proof"] == "proof.json"
        and report["binary_sha256"] == binary_sha
        and report["proof_sha256"] == proof_sha == digest(proof_bytes)
        and report["reported_compute_ms"] == proof["compute_ms"]
        and report["solve_wall_seconds"] >= proof["compute_ms"] / 1000
        and proof["total_ops"] > 0
    ):
        raise ValueError(f"{folder}: incomplete or mismatched signed solve")
    audit(proof)
    subprocess.run([str(verifier), "verify", str(folder / "proof.json")], check=True, capture_output=True)
    return report, proof, digest(report_bytes)


def report(verifier):
    old_report, old_proof, _ = load(
        BASE, "collector-result.json",
        "95a433469077b9330c6eb965b06b5f07db2f008bf4da2cc77e26aa5d8a465a50",
        "c7309e19eea3e926f7161c53fb506967360ae6ae8bae229bb6c96b5009f247e2",
        21600, verifier,
    )
    new_report, new_proof, report_sha = load(
        CANDIDATE, "collector-result.json", EXPECTED_BINARY, EXPECTED_PROOF, 43200, verifier
    )
    if report_sha != EXPECTED_REPORT:
        raise ValueError("candidate report differs from archived workstation output")
    for key in ("beacon", "public_key_compressed", "signature_hex", "engine_revision"):
        if old_proof[key] != new_proof[key]:
            raise ValueError(f"candidate's signed target differs: {key}")
    patch_sha = digest((CANDIDATE / "candidate.patch").read_bytes())
    if patch_sha != EXPECTED_PATCH:
        raise ValueError("candidate source patch differs")
    log_names = ("solve.stderr.log", "solve.stdout.log", "verify.stdout.log")
    logs = {name: digest((CANDIDATE / name).read_bytes()) for name in log_names}
    old_rate = old_proof["total_ops"] / old_report["solve_wall_seconds"]
    new_rate = new_proof["total_ops"] / new_report["solve_wall_seconds"]
    return {
        "machine": "Windows 11 x64, i9-14900K; RTX 4090 concurrently searching BN-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "candidate_source_commit": "8abb266fe118fff155315eceded568e6c4034325",
        "candidate_patch_sha256": patch_sha,
        "candidate_binary_sha256": EXPECTED_BINARY,
        "candidate_report_sha256": report_sha,
        "candidate_proof_sha256": EXPECTED_PROOF,
        "candidate_log_sha256": logs,
        "compact_128": {
            "wall_seconds": old_report["solve_wall_seconds"],
            "operations": old_proof["total_ops"],
            "operations_per_second": round(old_rate, 3),
        },
        "batch_256": {
            "wall_seconds": new_report["solve_wall_seconds"],
            "operations": new_proof["total_ops"],
            "operations_per_second": round(new_rate, 3),
        },
        "observed_rate_gain_percent": round(100 * (new_rate / old_rate - 1), 3),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    data = report(args.binary)
    if args.write:
        OUTPUT.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    elif json.loads(OUTPUT.read_text(encoding="utf-8")) != data:
        raise ValueError("batch-256 audit differs from exact signed evidence")
    print(f"Audited batch-256 signed proof; observed rate gain {data['observed_rate_gain_percent']:.3f}%")


if __name__ == "__main__":
    main()
