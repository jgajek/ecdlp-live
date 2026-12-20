"""Audit complete signed SS-128 proofs from the matched warm-runtime trial."""

import argparse
import json
import subprocess
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/benchmarks/ss128-runtime-preload-2026-12-20"
SCHEMA = "ecdlp-participant/ss128-preload-comparison/v1"
FIELD_LOGS_SHA256 = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
CASES = {
    "baseline": ("released-v0.7.60", "3782664602182eb7df7ed23437cf5f47494f386ac2efc8bd49eb86b5cc076506", 1628),
    "candidate": ("preconfigured-runtime", "d4d6ecb17183e3c1a85015986fbd57d60523009877f1eb3362dd2ccc7c6a5436", 52),
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    proofs = {}
    for name, (variant, binary_hash, compute_ms) in CASES.items():
        result = json.loads((DATA / f"{name}-result.json").read_text(encoding="utf-8"))
        check(result["schema"] == SCHEMA and result["variant"] == variant, f"{name}: result identity")
        check(result["binary_sha256"] == binary_hash, f"{name}: reported executable hash")
        check(result["compute_ms"] == compute_ms, f"{name}: recorded target interval")
        check(result["elapsed_ms"] >= compute_ms > 0, f"{name}: elapsed timer")
        check(result["total_ops"] == 0, f"{name}: unexpected rho work")
        proof_path = DATA / result["proof"]
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        check(proof["schema"] == "ecdlp-participant/proof/v1", f"{name}: proof schema")
        check(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek", f"{name}: proof identity")
        check(proof["beacon"]["round"] == 34973812, f"{name}: signed round")
        check(proof["compute_ms"] == compute_ms and proof["total_ops"] == 0, f"{name}: proof timing")
        audit(proof)
        subprocess.run([str(args.binary), "verify", str(proof_path)], check=True)
        telemetry = (DATA / f"{name}.stderr.log").read_text(encoding="utf-8")
        line = next(line for line in telemetry.splitlines() if line.startswith("Curve-log search: "))
        work = json.loads(line.removeprefix("Curve-log search: "))
        check(work["field_logs_sha256"] == FIELD_LOGS_SHA256, f"{name}: certified log identity")
        check(work["trials"] == [0, 0], f"{name}: cached-target trial count")
        proofs[name] = proof
    baseline = proofs["baseline"]
    candidate = proofs["candidate"]
    check({k: v for k, v in baseline.items() if k != "compute_ms"} ==
          {k: v for k, v in candidate.items() if k != "compute_ms"},
          "candidate changed the signed solution")
    print("Two complete signed SS-128 proofs verified; cached-target post-beacon setup: 1628 ms -> 52 ms")


if __name__ == "__main__":
    main()
