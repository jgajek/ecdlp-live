"""Audit complete signed SS-128 fixed-projection comparisons, not kernel timings."""

import argparse
import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-fixed-projection-2026-12-25"
EXPECTED_RUNS = {
    "dec24-control-first": "2026-12-24",
    "dec23-candidate-first": "2026-12-23",
    "dec22-control-first": "2026-12-22",
    "dec21-candidate-first": "2026-12-21",
    "dec20-control-first": "2026-12-20",
    "dec19-candidate-first": "2026-12-19",
    "dec24-candidate-first-replay": "2026-12-24",
}


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest().upper()


def read_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def run_verified(command: list[str]) -> None:
    process = subprocess.run(command, capture_output=True, text=True, check=False)
    require(process.returncode == 0, f"verification failed: {command}: {process.stderr}")


def audit(binary: Path, evidence: Path, candidate_binary: Path | None = None) -> dict:
    manifest = read_json(evidence / "input-hashes.json")
    if candidate_binary is not None:
        require(sha256(candidate_binary) == manifest["binary_sha256"], "candidate executable hash mismatch")
    require(sha256(evidence / "compare.ps1") == manifest["runner_sha256"], "runner hash mismatch")
    require(
        {row["run"]: row["date"] for row in manifest["runs"]} == EXPECTED_RUNS,
        "run roster or dates differ",
    )
    runner = (evidence / "compare.ps1").read_text(encoding="utf-8")
    require("ECDLP_QUARTIC_FIXED_PROJECTION" in runner, "runner lacks projection switch")
    totals = {"baseline": [0, 0], "candidate": [0, 0]}
    pairs = []
    signatures_by_date = {}
    for row in manifest["runs"]:
        name, date = row["run"], row["date"]
        beacon_path = evidence / "beacons" / f"{date}.json"
        require(sha256(beacon_path) == row["beacon_sha256"], f"{name}: beacon hash mismatch")
        beacon = read_json(beacon_path)
        summary = read_json(evidence / name / "summary.json")
        require(summary["date"] == date and summary["submitted"] is False, f"{name}: summary")
        results = summary["results"]
        require(len(results) == 2, f"{name}: arm count")
        expected_order = ["candidate", "baseline"] if "candidate-first" in name else ["baseline", "candidate"]
        require([item["name"] for item in results] == expected_order, f"{name}: order")
        signatures = set()
        keys = set()
        for item in results:
            arm = item["name"]
            arm_dir = evidence / name / arm
            proof_path = arm_dir / "proof.json"
            proof = read_json(proof_path)
            require(sha256(proof_path) == item["proof_sha256"], f"{name}/{arm}: proof hash")
            require(item["binary_sha256"] == manifest["binary_sha256"], f"{name}/{arm}: binary hash")
            require(proof["schema"] == "ecdlp-participant/proof/v1", f"{name}/{arm}: schema")
            require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek", f"{name}/{arm}: target")
            require(proof["beacon"] == beacon, f"{name}/{arm}: beacon")
            require(proof["compute_ms"] == item["compute_ms"] > 0, f"{name}/{arm}: compute")
            require(proof["signature_hex"] == item["signature_hex"], f"{name}/{arm}: signature")
            search = [
                line.removeprefix("Curve-log search: ")
                for line in (arm_dir / "stderr.log").read_text(encoding="utf-8").splitlines()
                if line.startswith("Curve-log search: ")
            ]
            require(len(search) == 1, f"{name}/{arm}: search telemetry")
            telemetry = json.loads(search[0])
            require(telemetry["trials"][1] == item["trials"] > 0, f"{name}/{arm}: trials")
            require(telemetry["method"] == "tate-dual-side-smooth-lift/v1", f"{name}/{arm}: method")
            require(telemetry["field_logs_sha256"] == "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283", f"{name}/{arm}: certified logs")
            rate = item["trials"] * 1000 / item["compute_ms"]
            require(math.isclose(rate, item["trials_per_second"], rel_tol=1e-12), f"{name}/{arm}: rate")
            run_verified([str(binary), "verify", str(proof_path)])
            run_verified([sys.executable, str(ROOT / "scripts/audit_ecdsa.py"), str(proof_path)])
            totals[arm][0] += item["trials"]
            totals[arm][1] += item["compute_ms"]
            signatures.add(proof["signature_hex"])
            keys.add(proof["public_key_compressed"])
        require(len(signatures) == len(keys) == 1, f"{name}: differing signed targets")
        signature = signatures.pop()
        require(signatures_by_date.get(date, signature) == signature, f"{name}: date replay signature")
        signatures_by_date.setdefault(date, signature)
        by_arm = {item["name"]: item for item in results}
        change = by_arm["candidate"]["trials_per_second"] / by_arm["baseline"]["trials_per_second"] - 1
        pairs.append({"run": name, "date": date, "rate_change_percent": round(change * 100, 4)})
    smoke_dir = evidence / "default-smoke-dec24"
    smoke = read_json(smoke_dir / "metadata.json")
    smoke_proof_path = smoke_dir / "proof.json"
    smoke_proof = read_json(smoke_proof_path)
    require(smoke["projection_switch"] == "unset" and smoke["submitted"] is False, "default smoke metadata")
    require(smoke["date"] == "2026-12-24" and smoke["curve"] == "ss-128", "default smoke target")
    require(sha256(smoke_proof_path) == smoke["proof_sha256"], "default smoke proof hash")
    require(smoke_proof["beacon"] == read_json(evidence / "beacons/2026-12-24.json"), "default smoke beacon")
    require(smoke_proof["signature_hex"] == signatures_by_date["2026-12-24"], "default smoke signature")
    require(smoke_proof["compute_ms"] == smoke["compute_ms"], "default smoke compute time")
    smoke_search = [
        line.removeprefix("Curve-log search: ")
        for line in (smoke_dir / "stderr.log").read_text(encoding="utf-8").splitlines()
        if line.startswith("Curve-log search: ")
    ]
    require(len(smoke_search) == 1, "default smoke search telemetry")
    require(json.loads(smoke_search[0])["trials"][1] == smoke["trials"], "default smoke trials")
    run_verified([str(binary), "verify", str(smoke_proof_path)])
    run_verified([sys.executable, str(ROOT / "scripts/audit_ecdsa.py"), str(smoke_proof_path)])
    base_rate = totals["baseline"][0] * 1000 / totals["baseline"][1]
    candidate_rate = totals["candidate"][0] * 1000 / totals["candidate"][1]
    return {
        "proofs_audited": 2 * len(pairs) + 1,
        "matched_proofs": 2 * len(pairs),
        "pairs": pairs,
        "baseline_trials": totals["baseline"][0],
        "baseline_compute_ms": totals["baseline"][1],
        "baseline_trials_per_second": round(base_rate, 3),
        "candidate_trials": totals["candidate"][0],
        "candidate_compute_ms": totals["candidate"][1],
        "candidate_trials_per_second": round(candidate_rate, 3),
        "aggregate_rate_change_percent": round((candidate_rate / base_rate - 1) * 100, 4),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--candidate-binary", type=Path)
    parser.add_argument("--evidence", type=Path, default=EVIDENCE)
    args = parser.parse_args()
    try:
        candidate_binary = args.candidate_binary.resolve() if args.candidate_binary else None
        print(json.dumps(audit(args.binary.resolve(), args.evidence.resolve(), candidate_binary), indent=2))
    except (KeyError, ValueError, OSError) as error:
        sys.exit(f"Audit failed: {error}")
