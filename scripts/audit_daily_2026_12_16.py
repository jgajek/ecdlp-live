"""Audit December 16 accepted solves and complete signed comparisons."""

import argparse
import hashlib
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
    compare = json.loads((EVIDENCE / "ecdlp-80-precomputed-v0.7.41.json").read_text(encoding="utf-8"))
    path = EVIDENCE / compare["proof"]
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != compare["proof_sha256"]:
        raise ValueError("prepared ECDLP-80 proof digest changed")
    proof = json.loads(data)
    original = json.loads((EVIDENCE / "proofs" / "ecdlp-80.json").read_text(encoding="utf-8"))
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        if proof[field] != original[field]:
            raise ValueError(f"prepared ECDLP-80 signature differs on {field}")
    if (proof["curve_id"], proof["handle"], proof["compute_ms"]) != (
        "ecdlp-80", "jgajek", compare["native_compute_ms"]
    ) or compare["online_complete_seconds"] <= 0:
        raise ValueError("prepared ECDLP-80 timing or identity changed")
    if (compare["site_response"]["reconciled"], compare["site_response"]["existing_proof_id"]) != (True, 3428):
        raise ValueError("prepared ECDLP-80 site response changed")
    audit(proof)
    verified = subprocess.run(
        [str(binary), "verify", str(path)],
        capture_output=True, text=True, timeout=30, check=False,
    )
    if verified.returncode:
        raise ValueError(f"prepared ECDLP-80 native verification failed: {verified.stderr}")
    high = json.loads((EVIDENCE / "ecdlp-80-precomputed-fill75.json").read_text(encoding="utf-8"))
    high_path = EVIDENCE / high["proof"]
    high_data = high_path.read_bytes()
    if hashlib.sha256(high_data).hexdigest() != high["proof_sha256"]:
        raise ValueError("75%-fill ECDLP-80 proof digest changed")
    high_proof = json.loads(high_data)
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        if high_proof[field] != original[field]:
            raise ValueError(f"75%-fill ECDLP-80 signature differs on {field}")
    table = high["public_table"]
    if (high["curve"], high["round"], high["handle"], high_proof["compute_ms"]) != (
        "ecdlp-80", 34858612, "jgajek", high["native_compute_ms"]
    ) or high["submitted"] is not False or high["online_complete_seconds"] <= 0:
        raise ValueError("75%-fill ECDLP-80 timing or identity changed")
    if (table["fill_percent"], table["stored_endpoints"], table["slots"], table["bytes"],
            table["cache_loaded"]) != (75, 805306368, 1073741824, 17179869268, True):
        raise ValueError("75%-fill ECDLP-80 table geometry changed")
    if high["comparison"]["result"] != "ecdlp-80-precomputed-v0.7.41.json" or (
        high["comparison"]["online_complete_seconds"] != compare["online_complete_seconds"]
    ):
        raise ValueError("75%-fill baseline comparison changed")
    audit(high_proof)
    verified = subprocess.run(
        [str(binary), "verify", str(high_path)],
        capture_output=True, text=True, timeout=30, check=False,
    )
    if verified.returncode:
        raise ValueError(f"75%-fill ECDLP-80 native verification failed: {verified.stderr}")
    released = json.loads((EVIDENCE / "ecdlp-80-precomputed-fill75-v0.7.45.json").read_text(encoding="utf-8"))
    released_path = EVIDENCE / released["proof"]
    released_bytes = released_path.read_bytes()
    if hashlib.sha256(released_bytes).hexdigest() != released["proof_sha256"]:
        raise ValueError("v0.7.45 high-fill ECDLP-80 proof digest changed")
    released_proof = json.loads(released_bytes)
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        if released_proof[field] != original[field]:
            raise ValueError(f"v0.7.45 high-fill ECDLP-80 differs on {field}")
    build = json.loads((EVIDENCE / released["evidence"]["build_output"]).read_text(encoding="utf-8"))
    solve = json.loads((EVIDENCE / released["evidence"]["solve_output"]).read_text(encoding="utf-8"))
    released_table = released["public_table"]
    if not build["cache_verified"] or build["cache_loaded"] or not solve["cache_loaded"]:
        raise ValueError("v0.7.45 high-fill cache build/load status changed")
    if (released_table["bytes"], released_table["fill_percent"], released_table["stored_endpoints"],
            released_table["slots"]) != (
            build["cache_bytes"], build["table_fill_percent"], build["stored_endpoints"],
            build["table_slots"]
    ) or (solve["table_fill_percent"], solve["stored_endpoints"], solve["table_slots"]) != (75, 805306368, 1073741824):
        raise ValueError("v0.7.45 high-fill cache geometry changed")
    if (released["curve"], released["round"], released["handle"], released["submitted"],
            released["native_compute_ms"], released["online_complete_seconds"]) != (
            "ecdlp-80", 34858612, "jgajek", False, released_proof["compute_ms"],
            solve["online_complete_seconds"]
    ) or released["comparison"]["result"] != "ecdlp-80-precomputed-fill75.json":
        raise ValueError("v0.7.45 high-fill timing or identity changed")
    build_log = (EVIDENCE / released["evidence"]["build_task_log"]).read_text(encoding="utf-8")
    solve_log = (EVIDENCE / released["evidence"]["solve_task_log"]).read_text(encoding="utf-8")
    if f"PASS cache={build['table_cache']} sha256={released_table['sha256']}" not in build_log or (
        f"PASS wall_ms={released['wrapper_wall_ms']} compute_ms={released['native_compute_ms']} "
        f"proof_sha256={released['proof_sha256']}" not in solve_log
    ):
        raise ValueError("v0.7.45 high-fill task logs differ from the result")
    audit(released_proof)
    verified = subprocess.run(
        [str(binary), "verify", str(released_path)],
        capture_output=True, text=True, timeout=30, check=False,
    )
    if verified.returncode:
        raise ValueError(f"v0.7.45 high-fill ECDLP-80 native verification failed: {verified.stderr}")
    print("Eight December 16 site entries and three additional signed ECDLP-80 solves passed native, independent and receipt audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
