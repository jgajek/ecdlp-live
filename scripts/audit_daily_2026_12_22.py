"""Independently audit the submitted December 22 workstation proofs."""

import argparse
import gzip
import hashlib
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/benchmarks/daily-2026-12-22"
DATE = "2026-12-22"
ROUND = 35031412
HANDLE = "jgajek"
ANCHOR_MS = int(datetime(2026, 12, 22, tzinfo=timezone.utc).timestamp() * 1000)
IDS = {
    "ecdlp-36": 3791,
    "ss-36": 3792,
    "ecdlp-52": 3795,
    "ss-52": 3796,
    "ecdlp-64": 3798,
    "ss-68": 3801,
    "ecdlp-80": 3808,
    "ecdlp-96": 3834,
    "ss-128": 3806,
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()

    states = {}
    log = gzip.decompress((DATA / "daily/ecdlp-96.stderr.log.gz").read_bytes())
    check(hashlib.sha256(log).hexdigest() ==
          "00a2eaafecce789a4265ef7e75e7a321e12c185ba53cc0092ea94490e450374b",
          "ECDLP-96 solver log hash")
    for folder in ("daily", "ss-128"):
        state = json.loads((DATA / folder / "status.json").read_text(encoding="utf-8"))
        beacon = json.loads((DATA / folder / "beacon.json").read_text(encoding="utf-8"))
        check(state["date"] == DATE and state["round"] == ROUND, f"{folder}: state date/round")
        check(state["handle"] == HANDLE, f"{folder}: state handle")
        check(beacon["round"] == ROUND, f"{folder}: beacon round")
        states[folder] = (state, beacon)

    for curve, proof_id in IDS.items():
        folder = "ss-128" if curve == "ss-128" else "daily"
        state, beacon = states[folder]
        job = next(job for job in state["jobs"] if job["curve"] == curve)
        check(job["status"] == "submitted", f"{curve}: status")
        receipt = job["receipt"]
        check(receipt["ok"], f"{curve}: rejected receipt")
        submitted = receipt["submission"]
        check(submitted["id"] == proof_id, f"{curve}: proof ID")
        check(submitted["curveId"] == curve and submitted["handle"] == HANDLE, f"{curve}: receipt identity")
        check(submitted["round"] == ROUND, f"{curve}: receipt round")

        proof_path = DATA / folder / f"{curve}-{ROUND}-{HANDLE}.json"
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        check(proof["curve_id"] == curve and proof["handle"] == HANDLE, f"{curve}: proof identity")
        check(proof["message"] == f"ecdlp.live|v1|{curve}|{ROUND}|{HANDLE}", f"{curve}: message")
        check(proof["beacon"]["round"] == ROUND, f"{curve}: proof round")
        check(proof["beacon"]["randomness"] == beacon["randomness"], f"{curve}: beacon randomness")
        check(proof["beacon"]["signature"] == beacon["signature"], f"{curve}: beacon signature")
        check(submitted["publicKeyHex"] == proof["public_key_compressed"], f"{curve}: receipt key")
        check(submitted["signatureHex"] == proof["signature_hex"], f"{curve}: receipt signature")
        if submitted.get("computeMs") is not None:
            check(submitted["computeMs"] == proof["compute_ms"], f"{curve}: receipt compute time")
        if curve == "ecdlp-96":
            check(receipt["isFirstBlood"] and receipt["dailyRank"] == 1 and
                  not receipt["isAllTimeRecord"], "ECDLP-96 daily first blood")
            check(proof["compute_ms"] == 73934816 and
                  proof["total_ops"] == 458194013913088,
                  "ECDLP-96 proof compute and operation count")
        audit(proof)
        subprocess.run([str(args.binary), "verify", str(proof_path)], check=True, capture_output=True)

        bundle = json.loads((DATA / "published-bundles" / f"{proof_id}.json").read_text(encoding="utf-8"))
        check(bundle["schema"] == "ecdlp.live/offline-verification-bundle/v1", f"{curve}: bundle schema")
        published = bundle["proof"]
        check(published["id"] == proof_id and published["curveId"] == curve, f"{curve}: published ID")
        check(published["handle"] == HANDLE and published["canonicalMessage"] == proof["message"], f"{curve}: published identity")
        check(published["signatureHex"] == proof["signature_hex"], f"{curve}: published signature")
        check(published["solveMs"] == submitted["solveMs"], f"{curve}: published site clock")
        check(published["verifiedAtMs"] == submitted["verifiedAtMs"], f"{curve}: published verification")
        check(bundle["curve"]["derivedPublicKey"]["compressedHex"] == proof["public_key_compressed"], f"{curve}: published key")
        drand = bundle["drand"]
        check(drand["round"] == ROUND and drand["utcDate"] == DATE, f"{curve}: published round")
        check(drand["randomnessHex"] == proof["beacon"]["randomness"], f"{curve}: published randomness")
        check(drand["signatureHex"] == proof["beacon"]["signature"], f"{curve}: published beacon signature")
        if receipt.get("reconciled"):
            check(receipt.get("source") == "published-proof-bundle", f"{curve}: reconciliation source")
        else:
            check(submitted["utcDate"] == DATE, f"{curve}: receipt date")
            check(submitted["solveMs"] == submitted["receivedAtMs"] - ANCHOR_MS, f"{curve}: site clock")
        print(f"{curve}: independently verified signed proof #{proof_id}, site clock {submitted['solveMs']} ms")


if __name__ == "__main__":
    main()
