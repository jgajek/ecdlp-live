"""Audit December 17 accepted proofs and two signed 36-bit CUDA replays."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/daily-2026-12-17"
IDS = {
    "ecdlp-36": 3490,
    "ss-36": 3491,
    "ecdlp-52": 3479,
    "ss-52": 3482,
    "ecdlp-64": 3484,
    "ss-68": 3485,
    "ecdlp-80": 3487,
    "ss-128": 3488,
}


def check(binary: Path) -> None:
    record = json.loads((EVIDENCE / "audited-results.json").read_text(encoding="utf-8"))
    if (record["utc_date"], record["round"], record["handle"],
            len(record["results"])) != ("2026-12-17", 34887412, "jgajek", 8):
        raise ValueError("unexpected daily result identity")
    if {row["curve"]: row["site_proof_id"] for row in record["results"]} != IDS:
        raise ValueError("missing or duplicated site-accepted curve")
    beacons = []
    accepted_proofs = {}
    for row in record["results"]:
        curve = row["curve"]
        proof_path = EVIDENCE / row["proof"]
        receipt_path = EVIDENCE / row["receipt"]
        if proof_path.name != f"{curve}-34887412-jgajek.json" or (
            receipt_path.name != f"{curve}-receipt.json"
        ):
            raise ValueError(f"{curve}: unexpected evidence path")
        proof_bytes, receipt_bytes = proof_path.read_bytes(), receipt_path.read_bytes()
        if hashlib.sha256(proof_bytes).hexdigest() != row["proof_sha256"] or (
            hashlib.sha256(receipt_bytes).hexdigest() != row["receipt_sha256"]
        ):
            raise ValueError(f"{curve}: evidence hash changed")
        proof, receipt = json.loads(proof_bytes), json.loads(receipt_bytes)
        accepted_proofs[curve] = proof
        beacons.append(proof["beacon"])
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"],
                proof["compute_ms"]) != (
                curve, "jgajek", 34887412, row["native_compute_ms"]
        ):
            raise ValueError(f"{curve}: proof identity or compute clock changed")
        sub = receipt["submission"]
        if not receipt["ok"] or (
            sub["id"], sub["curveId"], sub["handle"], sub["round"],
            sub["signatureHex"], sub["publicKeyHex"], sub["computeMs"], sub["solveMs"]
        ) != (
            IDS[curve], curve, "jgajek", 34887412,
            proof["signature_hex"], proof["public_key_compressed"],
            row["native_compute_ms"], row["site_solve_ms"]
        ) or sub["utcDate"] != "2026-12-17" or sub["solveMs"] <= 0:
            raise ValueError(f"{curve}: site receipt differs from proof")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(proof_path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{curve}: native verification failed: {verified.stderr}")
    if any(beacon != beacons[0] for beacon in beacons[1:]):
        raise ValueError("eight curves used different signed beacons")
    for curve, expected_ms, expected_hash in (
        ("ecdlp-36", 274, "5f02dd650f7c422adb923d560d786cd812f8942c930dfca30bb132fdf2139e26"),
        ("ss-36", 258, "6256b9f5572444e2299ad694095ddd2466d2e807a61c5774d3dacef4c35c640f"),
    ):
        path = EVIDENCE / f"{curve}-cuda-dp5-replay.json"
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != expected_hash:
            raise ValueError(f"{curve}: CUDA replay proof hash changed")
        proof = json.loads(data)
        accepted = accepted_proofs[curve]
        if (proof["curve_id"], proof["handle"], proof["compute_ms"],
                proof["engine_revision"]) != (
                curve, "jgajek", expected_ms,
                "07a74e0560607149c665a9707ae038b182574a82+cuda-mont96-v2"
        ) or any(proof[field] != accepted[field] for field in (
            "beacon", "public_key_compressed", "message", "signature_hex"
        )):
            raise ValueError(f"{curve}: CUDA replay differs from the accepted signed target")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{curve}: CUDA replay native verification failed: {verified.stderr}")
    gpu = json.loads((EVIDENCE / "gpu-status.json").read_text(encoding="utf-8"))
    for curve in ("ecdlp-36", "ss-36"):
        failed = next(job for job in gpu["jobs"] if job["curve"] == curve)
        log = (EVIDENCE / f"{curve}-gpu-failure.stderr.log").read_text(encoding="utf-8")
        submitted = (EVIDENCE / f"{curve}-submit.stdout.log").read_text(encoding="utf-8")
        if failed["status"] != "stopped" or (
            "GPU distinguished-point buffer overflow" not in failed["error"]
        ) or "GPU distinguished-point buffer overflow" not in log or (
            f'"curveId":"{curve}"' not in submitted or "Accepted:" not in submitted
        ):
            raise ValueError(f"{curve}: CPU rescue history changed")
    print("Eight December 17 site-accepted proofs and two CUDA replays passed native and independent audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
