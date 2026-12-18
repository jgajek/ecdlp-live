"""Audit the complete signed ECDLP-80 two-fold reduction CPU comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "docs/benchmarks/cpu80-batch256-2026-12-18"
CANDIDATE = ROOT / "docs/benchmarks/cpu80-twofold-2026-12-18"
OUTPUT = CANDIDATE / "audited-result.json"
EXPECTED_BINARY = "1fa3018335a9636de0311cebce802f330f144ae1982d292dd3e59251b77a9431"
EXPECTED_SOURCE = "811dfe46e22218b4e20ca175c1e1a55b3e762988dddad49ad60edf1c1f0f31c0"
EXPECTED_PROOF = "7549e8f32c61d8b9aebccdee7c1044c28054bbe67a047946942dbf389007aca8"
EXPECTED_REPORT = "c78d0d30ab483feed5476ea113000bb7615f95e46add24346833293cf61cf1d3"
EXPECTED_PATCH = "38d3ec0ae65e098e18143f47ca876c25bbb20f5423bb24c1edb1650caf83726d"
EXPECTED_BEACON = "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080"
EXPECTED_BASE_PROOF = "d0bf66ac8462c0125d4ebda16996c45a16611f5247bd21dd815d935248218c1e"
EXPECTED_BASE_REPORT = "8f193934e48feb28da15004bc465ff0ea10686b952f1d60410d49c3ffb7246cc"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def report(verifier, source):
    if source is not None and digest(source.read_bytes()) != EXPECTED_SOURCE:
        raise ValueError("candidate source archive hash mismatch")
    report_bytes = (CANDIDATE / "collector-result.json").read_bytes()
    proof_bytes = (CANDIDATE / "proof.json").read_bytes()
    base_report_bytes = (BASE / "collector-result.json").read_bytes()
    base_proof_bytes = (BASE / "proof.json").read_bytes()
    if digest(report_bytes) != EXPECTED_REPORT or digest(proof_bytes) != EXPECTED_PROOF:
        raise ValueError("archived candidate evidence hash mismatch")
    if digest(base_report_bytes) != EXPECTED_BASE_REPORT or digest(base_proof_bytes) != EXPECTED_BASE_PROOF:
        raise ValueError("archived batch-256 control evidence hash mismatch")
    candidate_report = json.loads(report_bytes.decode("utf-8-sig"))
    candidate_proof = json.loads(proof_bytes.decode("utf-8-sig"))
    base_report = json.loads(base_report_bytes.decode("utf-8-sig"))
    base_proof = json.loads(base_proof_bytes.decode("utf-8-sig"))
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
        raise ValueError("incomplete or mismatched two-fold signed solve")
    for field in ("beacon", "public_key_compressed", "signature_hex", "engine_revision"):
        if candidate_proof[field] != base_proof[field]:
            raise ValueError(f"signed target differs from batch-256 control: {field}")
    audit(base_proof)
    audit(candidate_proof)
    subprocess.run(
        [str(verifier), "verify", str(CANDIDATE / "proof.json")],
        check=True,
        capture_output=True,
    )
    patch = digest((CANDIDATE / "candidate.patch").read_bytes())
    if patch != EXPECTED_PATCH:
        raise ValueError("two-fold source patch hash mismatch")
    logs = {
        name: digest((CANDIDATE / name).read_bytes())
        for name in ("solve.stderr.log", "solve.stdout.log", "verify.stdout.log")
    }
    base_rate = base_proof["total_ops"] / base_report["solve_wall_seconds"]
    candidate_rate = candidate_proof["total_ops"] / candidate_report["solve_wall_seconds"]
    return {
        "machine": "Windows 11 x64, i9-14900K; RTX 4090 concurrently searching BN-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "control_source_commit": "8abb266fe118fff155315eceded568e6c4034325",
        "candidate_source_commit": "fc8c350ff6bca3b830b1d84de80192b6be79f513",
        "candidate_source_archive_sha256": EXPECTED_SOURCE,
        "candidate_patch_sha256": patch,
        "candidate_binary_sha256": EXPECTED_BINARY,
        "candidate_report_sha256": EXPECTED_REPORT,
        "candidate_proof_sha256": EXPECTED_PROOF,
        "candidate_log_sha256": logs,
        "prior_batch_256": {
            "wall_seconds": base_report["solve_wall_seconds"],
            "operations": base_proof["total_ops"],
            "operations_per_second": round(base_rate, 3),
        },
        "twofold_batch_256": {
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
        raise ValueError("two-fold audit differs from exact signed evidence")
    print(f"Audited two-fold signed proof; rate change {data['observed_rate_change_percent']:.3f}%")


if __name__ == "__main__":
    main()
