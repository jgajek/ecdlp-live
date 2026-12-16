"""Audit both released CUDA cache-fill solves of the signed December 15 ECDLP-80 target."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ecdlp80-fill-pair-2026-12-16"
FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")


def check(binary: Path) -> None:
    record = json.loads((EVIDENCE / "audited-results.json").read_text(encoding="utf-8"))
    original = json.loads(
        (ROOT / "docs/benchmarks/daily-extra-2026-12-15/ecdlp-80.json").read_text(
            encoding="utf-8"
        )
    )
    if (record["curve"], record["round"], record["handle"], record["client_version"],
            len(record["cases"])) != ("ecdlp-80", 34829812, "jgajek", "v0.7.45", 2):
        raise ValueError("comparison identity changed")
    if [case["fill_percent"] for case in record["cases"]] != [75, 50]:
        raise ValueError("expected 75% and 50% cases")
    for case in record["cases"]:
        fill = case["fill_percent"]
        proof_path = EVIDENCE / case["proof"]
        proof_bytes = proof_path.read_bytes()
        if hashlib.sha256(proof_bytes).hexdigest() != case["proof_sha256"]:
            raise ValueError(f"{fill}% proof digest changed")
        proof = json.loads(proof_bytes)
        if any(proof[field] != original[field] for field in FIELDS):
            raise ValueError(f"{fill}% proof differs from accepted signed target")
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"],
                proof["compute_ms"], case["submitted"]) != (
                "ecdlp-80", "jgajek", 34829812, case["native_compute_ms"], False
        ):
            raise ValueError(f"{fill}% proof identity or timing changed")
        output = json.loads((EVIDENCE / case["stdout"]).read_text(encoding="utf-8"))
        if (output["cache_loaded"], output["table_fill_percent"],
                output["stored_endpoints"], output["table_slots"],
                output["online_complete_seconds"], output["preparation_seconds"]) != (
                True, fill, case["stored_endpoints"], record["table_slots"],
                case["online_complete_seconds"], case["cache_reload_seconds"]
        ):
            raise ValueError(f"{fill}% saved CUDA output changed")
        task = (EVIDENCE / case["task_log"]).read_text(encoding="utf-8")
        passed = (f"PASS fill={fill} wall_ms={case['wrapper_wall_ms']} "
                  f"compute_ms={case['native_compute_ms']} "
                  f"proof_sha256={case['proof_sha256']}")
        if passed not in task or case["wrapper_wall_ms"] <= case["native_compute_ms"]:
            raise ValueError(f"{fill}% task result changed")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(proof_path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{fill}% native verifier failed: {verified.stderr}")
    print("Two released CUDA ECDLP-80 signed cache-fill solves passed native and independent audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
