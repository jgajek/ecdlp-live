"""Independently audit the eight submitted December 18 workstation solves."""

import argparse
import json
import subprocess
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/benchmarks/daily-2026-12-18"
IDS = {
    "ecdlp-36": 3534,
    "ss-36": 3540,
    "ecdlp-52": 3538,
    "ss-52": 3527,
    "ecdlp-64": 3541,
    "ss-68": 3525,
    "ecdlp-80": 3555,
    "ss-128": 3552,
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def verify_receipt(curve, proof, receipt):
    check(receipt["ok"], f"{curve}: site rejected proof")
    submitted = receipt["submission"]
    check(submitted["id"] == IDS[curve], f"{curve}: unexpected site ID")
    check(submitted["curveId"] == proof["curve_id"], f"{curve}: receipt curve")
    check(submitted["handle"] == proof["handle"], f"{curve}: receipt handle")
    check(submitted["round"] == proof["beacon"]["round"], f"{curve}: receipt round")
    check(
        submitted["publicKeyHex"] == proof["public_key_compressed"],
        f"{curve}: receipt public key",
    )
    check(submitted["signatureHex"] == proof["signature_hex"], f"{curve}: receipt signature")
    return submitted["solveMs"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    status = json.loads((DATA / "status-at-80.json").read_text(encoding="utf-8"))
    check(status["date"] == "2026-12-18" and status["round"] == 34916212, "status round")
    check(status["handle"] == "jgajek", "status handle")
    for curve, expected_id in IDS.items():
        if curve in ("ecdlp-80", "ss-128"):
            proof_path = DATA / curve / "proof.json"
            job_status = (
                status
                if curve == "ecdlp-80"
                else json.loads((DATA / curve / "status.json").read_text(encoding="utf-8"))
            )
            check(
                job_status["date"] == status["date"]
                and job_status["round"] == status["round"]
                and job_status["handle"] == status["handle"],
                f"{curve}: daily status identity",
            )
            job = next(x for x in job_status["jobs"] if x["curve"] == curve)
            check(job["status"] == "submitted", f"{curve}: daily status")
            receipt = job["receipt"]
        else:
            folder = DATA / ("small" if curve in ("ecdlp-36", "ss-36", "ecdlp-52", "ss-52") else curve)
            proof_path = folder / f"{curve}-34916212-jgajek.json"
            outcome = json.loads(
                (folder / f"{curve}-34916212-jgajek-outcome.json").read_text(encoding="utf-8")
            )
            check(outcome["curve"] == curve and outcome["round"] == status["round"], "outcome identity")
            check(outcome["status"] == "accepted-outside-record", f"{curve}: outcome status")
            receipt = outcome["receipt"]
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        check(proof["curve_id"] == curve and proof["handle"] == status["handle"], "proof identity")
        check(proof["beacon"]["round"] == status["round"], "proof round")
        audit(proof)
        subprocess.run([str(args.binary), "verify", str(proof_path)], check=True)
        solve_ms = verify_receipt(curve, proof, receipt)
        check(receipt["submission"]["id"] == expected_id, "site ID")
        print(f"{curve}: verified signed proof #{expected_id}, site clock {solve_ms} ms")


if __name__ == "__main__":
    main()
