"""Independently audit nine submitted December 20 workstation proofs."""

import argparse
import gzip
import hashlib
import json
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/benchmarks/daily-2026-12-20"
DATE = "2026-12-20"
ROUND = 34973812
HANDLE = "jgajek"
ANCHOR_MS = int(datetime(2026, 12, 20, tzinfo=timezone.utc).timestamp() * 1000)
LAUNCHER_SHA256 = "33ca6ba1f6089beaee867a53740aabdc3bfc43c2bd516f6345322a7e8d83cc94"
SPRINT_BINARY_SHA256 = "83af84765ca30394c5fcef790344d06d3df9e847d1f284ec2cc5d91b45405778"
IDS = {
    "ecdlp-36": 3650,
    "ecdlp-52": 3654,
    "ecdlp-64": 3645,
    "ss-36": 3658,
    "ss-52": 3653,
    "ss-68": 3647,
    "ecdlp-80": 3682,
    "ss-128": 3679,
    "bn-96": 3710,
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    launcher = (DATA / "sprint-launch.ps1").read_bytes()
    check(hashlib.sha256(launcher).hexdigest() == LAUNCHER_SHA256, "sprint launcher bytes")
    binary_pin = re.search(rb"\$ExpectedBinaryHash = '([0-9A-F]{64})'", launcher)
    check(binary_pin is not None and binary_pin.group(1).decode().lower() == SPRINT_BINARY_SHA256,
          "sprint candidate binary pin")
    check(b"candidates\\drand-next-2925c88\\ecdlp.exe" in launcher,
          "sprint candidate source path")
    for curve, expected_id in IDS.items():
        folder = DATA / (
            curve if curve in ("ecdlp-80", "ss-128", "bn-96") else
            "sprint/small" if curve in ("ecdlp-36", "ecdlp-52", "ss-36", "ss-52") else
            f"sprint/{curve}"
        )
        stem = f"{curve}-{ROUND}-{HANDLE}"
        proof_path = folder / f"{stem}.json"
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        check(proof["curve_id"] == curve and proof["handle"] == HANDLE, f"{curve}: proof identity")
        check(proof["beacon"]["round"] == ROUND, f"{curve}: proof round")
        check(proof["message"] == f"ecdlp.live|v1|{curve}|{ROUND}|{HANDLE}", f"{curve}: message")
        audit(proof)
        subprocess.run([str(args.binary), "verify", str(proof_path)], check=True)

        if curve in ("ecdlp-80", "ss-128", "bn-96"):
            state = json.loads((folder / "status.json").read_text(encoding="utf-8"))
            check(state["date"] == DATE and state["round"] == ROUND and state["handle"] == HANDLE, f"{curve}: daily state")
            job = next(job for job in state["jobs"] if job["curve"] == curve)
            check(job["status"] == "submitted", f"{curve}: daily job status")
            receipt = job["receipt"]
            if curve == "bn-96":
                check(job["method"] == "cuda-cubic-orbit", "bn-96: solver method")
                check(proof["compute_ms"] == 70641937, "bn-96: signed compute time")
                check(proof["total_ops"] == 217859765567488, "bn-96: signed operation count")
                check(proof["threads"] == 131072, "bn-96: GPU thread count")
                check(receipt["isFirstBlood"] is True and receipt["isAllTimeRecord"] is False,
                      "bn-96: site ranking")
                progress = re.findall(
                    r"\[cuda\] ([0-9.]+)s \| ([0-9.]+) M ops/s \| ([0-9]+) DPs",
                    gzip.decompress((folder / "bn-96.stderr.log.gz").read_bytes()).decode("utf-8-sig"),
                )
                check(progress and tuple(progress[-1]) == ("70632.9", "3084.52", "1621961"),
                      "bn-96: final CUDA progress log")
        else:
            outcome = json.loads((folder / f"{stem}-outcome.json").read_text(encoding="utf-8"))
            check(outcome["curve"] == curve and outcome["round"] == ROUND, f"{curve}: outcome identity")
            check(outcome["status"] == "accepted-outside-record", f"{curve}: outcome status")
            receipt = outcome["receipt"]
        check(receipt["ok"], f"{curve}: site rejected proof")
        submitted = receipt["submission"]
        check(submitted["id"] == expected_id, f"{curve}: site proof ID")
        check(submitted["curveId"] == curve, f"{curve}: site curve")
        check(submitted["handle"] == HANDLE and submitted["round"] == ROUND, f"{curve}: site identity")
        check(submitted["publicKeyHex"] == proof["public_key_compressed"], f"{curve}: site public key")
        check(submitted["signatureHex"] == proof["signature_hex"], f"{curve}: site signature")
        if curve == "bn-96":
            check(submitted["computeMs"] == proof["compute_ms"], "bn-96: site compute time")
        bundle = json.loads((DATA / "published-bundles" / f"{expected_id}.json").read_text(encoding="utf-8"))
        check(bundle["schema"] == "ecdlp.live/offline-verification-bundle/v1", f"{curve}: bundle schema")
        published = bundle["proof"]
        check(published["id"] == expected_id and published["curveId"] == curve, f"{curve}: published ID")
        check(published["handle"] == HANDLE and published["canonicalMessage"] == proof["message"], f"{curve}: published identity")
        check(published["signatureHex"] == proof["signature_hex"], f"{curve}: published signature")
        check(published["solveMs"] == submitted["solveMs"], f"{curve}: published site clock")
        check(published["verifiedAtMs"] == submitted["verifiedAtMs"], f"{curve}: published verification time")
        check(bundle["curve"]["derivedPublicKey"]["compressedHex"] == proof["public_key_compressed"], f"{curve}: published key")
        drand = bundle["drand"]
        check(drand["round"] == ROUND and drand["utcDate"] == DATE, f"{curve}: published round")
        check(drand["randomnessHex"] == proof["beacon"]["randomness"], f"{curve}: published randomness")
        check(drand["signatureHex"] == proof["beacon"]["signature"], f"{curve}: published beacon signature")
        if receipt.get("reconciled"):
            check(receipt.get("source") == "published-proof-bundle", f"{curve}: reconciliation source")
        else:
            check(submitted["utcDate"] == DATE, f"{curve}: site date")
            check(submitted["solveMs"] == submitted["receivedAtMs"] - ANCHOR_MS, f"{curve}: site clock")
        print(f"{curve}: verified signed proof #{expected_id}, site clock {submitted['solveMs']} ms")


if __name__ == "__main__":
    main()
