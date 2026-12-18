"""Audit the complete signed ECDLP-80 history-copy comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "docs/benchmarks/daily-2026-12-17/cpu80-baseline"
CANDIDATE = ROOT / "docs/benchmarks/cpu80-history-copy-2026-12-18"
EXPECTED_BINARY_SHA = {
    "baseline": "7b69c39bfd0823f4020883c9666489ffd2db9fe237288bc711fdc6d8799326e1",
    "candidate": "b64f196b526eb223e71641fc2e1992b8afd925c51a39e46befa76f06de2de666",
}
EXPECTED_BUDGET = {"baseline": 18000, "candidate": 21600}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def load_case(folder, result_name, label, verifier):
    result_bytes = (folder / result_name).read_bytes()
    result = json.loads(result_bytes.decode("utf-8-sig"))
    proof_bytes = (folder / "proof.json").read_bytes()
    proof = json.loads(proof_bytes.decode("utf-8-sig"))
    if not (
        result["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and result["status"] == "verified-native"
        and result["curve"] == proof["curve_id"] == "ecdlp-80"
        and result["date"] == "2026-12-17"
        and result["round"] == proof["beacon"]["round"] == 34887412
        and result["handle"] == proof["handle"] == "jgajek"
        and result["backend"] == "word-seeded-negation"
        and result["threads"] == proof["threads"] == 24
        and result["seconds_budget"] == EXPECTED_BUDGET[label]
        and result["proof"] == "proof.json"
        and result["proof_sha256"] == digest(proof_bytes)
        and result["binary_sha256"] == EXPECTED_BINARY_SHA[label]
        and result["reported_compute_ms"] == proof["compute_ms"]
        and result["solve_wall_seconds"] >= proof["compute_ms"] / 1000
    ):
        raise ValueError(f"{label}: incomplete or mismatched signed solve")
    audit(proof)
    subprocess.run([str(verifier), "verify", str(folder / "proof.json")], check=True, capture_output=True)
    return result, proof, result_bytes, proof_bytes


def report(binary):
    baseline, base_proof, base_result_bytes, base_proof_bytes = load_case(BASE, "results.json", "baseline", binary)
    candidate, candidate_proof, candidate_result_bytes, candidate_proof_bytes = load_case(
        CANDIDATE, "collector-result.json", "candidate", binary
    )
    if not (
        candidate["beacon_sha256"] == baseline["beacon_sha256"]
        and candidate_proof["beacon"] == base_proof["beacon"]
        and candidate_proof["public_key_compressed"] == base_proof["public_key_compressed"]
        and candidate_proof["signature_hex"] == base_proof["signature_hex"]
        and candidate_proof["engine_revision"] == base_proof["engine_revision"]
    ):
        raise ValueError("history-copy proof does not match the baseline signed target")
    logs = {path.name: digest(path.read_bytes()) for path in sorted(CANDIDATE.glob("*.log"))}
    if set(logs) != {"solve.stderr.log", "solve.stdout.log", "verify.stdout.log"}:
        raise ValueError("candidate raw log set incomplete")
    base_rate = base_proof["total_ops"] / baseline["solve_wall_seconds"]
    candidate_rate = candidate_proof["total_ops"] / candidate["solve_wall_seconds"]
    return {
        "machine": "Windows 11 x64, i9-14900K, RTX 4090 concurrently searching BN-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "binary_sha256": EXPECTED_BINARY_SHA,
        "baseline": {
            "report_sha256": digest(base_result_bytes),
            "proof_sha256": digest(base_proof_bytes),
            "wall_seconds": baseline["solve_wall_seconds"],
            "operations": base_proof["total_ops"],
            "operations_per_second": round(base_rate, 3),
        },
        "candidate": {
            "report_sha256": digest(candidate_result_bytes),
            "proof_sha256": digest(candidate_proof_bytes),
            "wall_seconds": candidate["solve_wall_seconds"],
            "operations": candidate_proof["total_ops"],
            "operations_per_second": round(candidate_rate, 3),
        },
        "observed_operation_rate_gain_percent": round((candidate_rate / base_rate - 1) * 100, 3),
        "candidate_log_sha256": logs,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    data = report(args.binary)
    path = CANDIDATE / "audited-result.json"
    if args.write:
        path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    elif json.loads(path.read_text(encoding="utf-8")) != data:
        raise ValueError("CPU80 history-copy report differs from exact signed solve evidence")
    print(f"Audited ECDLP-80 original signed proof; observed operation rate gain {data['observed_operation_rate_gain_percent']:.3f}%")


if __name__ == "__main__":
    main()
