"""Audit the eight archived, site-accepted December 16 signed solves."""

import argparse
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/daily-2026-12-16"
SPRINT_IDS = {
    "ecdlp-36": 3403,
    "ecdlp-52": 3398,
    "ecdlp-64": 3397,
    "ss-36": 3393,
    "ss-52": 3394,
    "ss-68": 3390,
}
LONG_IDS = {"ecdlp-80": 3428, "ss-128": 3425}


def check_receipt(proof: dict, receipt: dict, curve: str, proof_id: int) -> None:
    submission = receipt["submission"]
    if not receipt["ok"] or (
        submission["id"],
        submission["curveId"],
        submission["handle"],
        submission["round"],
        submission["signatureHex"],
        submission["publicKeyHex"],
    ) != (
        proof_id,
        curve,
        "jgajek",
        34858612,
        proof["signature_hex"],
        proof["public_key_compressed"],
    ):
        raise ValueError(f"{curve}: site receipt differs from proof")
    if submission["solveMs"] <= 0:
        raise ValueError(f"{curve}: missing site solve clock")


def check(binary: Path) -> None:
    for curve, proof_id in {**SPRINT_IDS, **LONG_IDS}.items():
        path = EVIDENCE / "proofs" / f"{curve}.json"
        proof = json.loads(path.read_text(encoding="utf-8-sig"))
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"]) != (
            curve, "jgajek", 34858612
        ):
            raise ValueError(f"{curve}: unexpected signed target")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{curve}: native verification failed: {verified.stderr}")
        if curve in SPRINT_IDS:
            outcome = json.loads((EVIDENCE / "sprint-outcomes" / f"{curve}.json").read_text(encoding="utf-8-sig"))
            if (outcome["curve"], outcome["round"], outcome["status"]) != (
                curve, 34858612, "accepted-outside-record"
            ) or outcome["local_ready_ms"] <= 0:
                raise ValueError(f"{curve}: sprint timing or status mismatch")
            receipt = outcome["receipt"]
        else:
            if proof["compute_ms"] <= 0:
                raise ValueError(f"{curve}: missing complete native solve timer")
            receipt = json.loads((EVIDENCE / f"{curve}-receipt.json").read_text(encoding="utf-8-sig"))
        check_receipt(proof, receipt, curve, proof_id)
    print("Eight December 16 signed solves passed native, independent and site-receipt audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
