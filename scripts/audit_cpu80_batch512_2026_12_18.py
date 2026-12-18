"""Audit the complete signed ECDLP-80 batch-512 CPU comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "docs/benchmarks/cpu80-batch256-2026-12-18"
CANDIDATE = ROOT / "docs/benchmarks/cpu80-batch512-2026-12-18"
OUTPUT = CANDIDATE / "audited-result.json"
EXPECTED_BINARY = "f1231d86e1e61b3fa0916492f737e7f41c92ce4711c8923d3d557577f3415e20"
EXPECTED_SOURCE = "6c5bc0146e6f0c557a909d68ef017bb6be45dade487fa1463e640c57b6667c2e"
EXPECTED_PROOF = "c64d0aab1d087b1b4225e6f205d1d8e47f77b245227083fe86a572ad43ac0a10"
EXPECTED_REPORT = "7ebb959d912fbb775283704b64d067c4edc9d688755e5320ffd0750afda97b23"
EXPECTED_PATCH = "c4ce662de6ccda88495ebff0cc1d34544ee46232a893e137c0198f6fb3715514"
EXPECTED_BEACON = "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080"
EXPECTED_BASE_PROOF = "d0bf66ac8462c0125d4ebda16996c45a16611f5247bd21dd815d935248218c1e"
EXPECTED_BASE_REPORT = "8f193934e48feb28da15004bc465ff0ea10686b952f1d60410d49c3ffb7246cc"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check_source(source):
    if source is not None and digest(source.read_bytes()) != EXPECTED_SOURCE:
        raise ValueError("candidate source archive hash mismatch")


def report(verifier, source):
    check_source(source)
    report_bytes = (CANDIDATE / "collector-result.json").read_bytes()
    proof_bytes = (CANDIDATE / "proof.json").read_bytes()
    candidate_report = json.loads(report_bytes.decode("utf-8-sig"))
    candidate_proof = json.loads(proof_bytes.decode("utf-8-sig"))
    base_report_bytes = (BASE / "collector-result.json").read_bytes()
    base_proof_bytes = (BASE / "proof.json").read_bytes()
    base_report = json.loads(base_report_bytes.decode("utf-8-sig"))
    base_proof = json.loads(base_proof_bytes.decode("utf-8-sig"))

    if digest(report_bytes) != EXPECTED_REPORT or digest(proof_bytes) != EXPECTED_PROOF:
        raise ValueError("archived candidate evidence hash mismatch")
    if digest(base_report_bytes) != EXPECTED_BASE_REPORT or digest(base_proof_bytes) != EXPECTED_BASE_PROOF:
        raise ValueError("archived batch-256 evidence hash mismatch")
    if not (
        candidate_report["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and candidate_report["status"] == "verified-native"
        and candidate_report["binary_sha256"] == EXPECTED_BINARY
        and candidate_report["beacon_sha256"] == EXPECTED_BEACON
        and candidate_report["curve"] == candidate_proof["curve_id"] == "ecdlp-80"
        and candidate_report["date"] == "2026-12-17"
        and candidate_report["round"] == candidate_proof["beacon"]["round"] == 34887412
        and candidate_report["handle"] == candidate_proof["handle"] == "jgajek"
        and candidate_report["backend"] == "word-seeded-negation"
        and candidate_report["threads"] == candidate_proof["threads"] == 24
        and candidate_report["seconds_budget"] == 43200
        and candidate_report["proof"] == "proof.json"
        and candidate_report["proof_sha256"] == EXPECTED_PROOF
        and candidate_report["reported_compute_ms"] == candidate_proof["compute_ms"]
        and candidate_report["solve_wall_seconds"] >= candidate_proof["compute_ms"] / 1000
        and candidate_proof["total_ops"] > 0
    ):
        raise ValueError("incomplete or mismatched batch-512 signed solve")
    for field in ("beacon", "public_key_compressed", "signature_hex", "engine_revision"):
        if candidate_proof[field] != base_proof[field]:
            raise ValueError(f"signed target differs from batch-256 baseline: {field}")
    audit(base_proof)
    audit(candidate_proof)
    subprocess.run(
        [str(verifier), "verify", str(CANDIDATE / "proof.json")],
        check=True,
        capture_output=True,
    )
    patch = digest((CANDIDATE / "candidate.patch").read_bytes())
    if patch != EXPECTED_PATCH:
        raise ValueError("candidate source patch hash mismatch")
    logs = {
        name: digest((CANDIDATE / name).read_bytes())
        for name in ("solve.stderr.log", "solve.stdout.log", "verify.stdout.log")
    }
    base_rate = base_proof["total_ops"] / base_report["solve_wall_seconds"]
    candidate_rate = candidate_proof["total_ops"] / candidate_report["solve_wall_seconds"]
    return {
        "machine": "Windows 11 x64, i9-14900K; RTX 4090 concurrently searching BN-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "candidate_source_commit": "21606ad4da75133d1c2c31a2bd6e9263be236efe",
        "candidate_source_archive_sha256": EXPECTED_SOURCE,
        "candidate_patch_sha256": patch,
        "candidate_binary_sha256": EXPECTED_BINARY,
        "candidate_report_sha256": EXPECTED_REPORT,
        "candidate_proof_sha256": EXPECTED_PROOF,
        "candidate_log_sha256": logs,
        "batch_256": {
            "wall_seconds": base_report["solve_wall_seconds"],
            "operations": base_proof["total_ops"],
            "operations_per_second": round(base_rate, 3),
        },
        "batch_512": {
            "wall_seconds": candidate_report["solve_wall_seconds"],
            "operations": candidate_proof["total_ops"],
            "operations_per_second": round(candidate_rate, 3),
        },
        "observed_rate_change_percent": round(100 * (candidate_rate / base_rate - 1), 3),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True, help="Trusted native verifier")
    parser.add_argument("--source", type=Path, help="Optional candidate source ZIP to hash")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    data = report(args.binary.resolve(), args.source)
    if args.write:
        OUTPUT.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    elif json.loads(OUTPUT.read_text(encoding="utf-8")) != data:
        raise ValueError("batch-512 audit differs from exact signed evidence")
    print(f"Audited batch-512 signed proof; rate change {data['observed_rate_change_percent']:.3f}%")


if __name__ == "__main__":
    main()
