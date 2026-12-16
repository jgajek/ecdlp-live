"""Audit the RTX 4090 public-table preparation and signed control solve."""

import hashlib
import json
import os
import subprocess
from pathlib import Path

from audit_ecdsa import audit, require


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs" / "validation" / "cuda-prepare-table-2026-12-16"
MANIFEST = json.loads((EVIDENCE / "validation.json").read_text(encoding="utf-8"))
EXE = ROOT / "target" / "release" / ("ecdlp.exe" if os.name == "nt" else "ecdlp")


def main():
    require(MANIFEST["schema"] == "ecdlp-live/cuda-prepare-table-validation/v1", "wrong schema")
    require(MANIFEST["platform"] == "Windows 11 x64, NVIDIA RTX 4090", "wrong platform")
    small = MANIFEST["small_table"]
    large = MANIFEST["ecdlp_80_table"]
    require(small["build"]["cache_loaded"] is False, "small table was not built")
    require(small["build"]["cache_verified"] is True, "fresh table was not verified")
    require(small["reload"]["cache_loaded"] is True, "small table was not reloaded")
    require(small["reload"]["cache_verified"] is True, "reloaded table was not verified")
    require(large["reload"]["cache_loaded"] is True, "full table was not reloaded")
    require(large["reload"]["cache_verified"] is True, "full table was not verified")
    require(small["bytes"] == 131156 and small["stored_endpoints"] == 4096, "small geometry changed")
    require(large["bytes"] == 17179869268 and large["stored_endpoints"] == 536870912, "full geometry changed")
    require(MANIFEST["corruption_test"]["exit_code"] != 0, "corrupted cache was accepted")
    require("checksum mismatch" in MANIFEST["corruption_test"]["error"], "wrong corruption failure")

    entry = MANIFEST["signed_control"]
    proof_path = EVIDENCE / entry["proof"]
    proof_data = proof_path.read_bytes()
    require(hashlib.sha256(proof_data).hexdigest() == entry["proof_sha256"], "proof digest changed")
    proof = json.loads(proof_data)
    require(proof["curve_id"] == "ecdlp-36", "wrong control curve")
    require(proof["beacon"]["round"] == 34858612, "wrong control round")
    require(proof["handle"] == "jgajek", "wrong control handle")
    accepted = json.loads(
        (ROOT / "docs" / "benchmarks" / "daily-2026-12-16" / "proofs" / "ecdlp-36.json").read_text(encoding="utf-8")
    )
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        require(proof[field] == accepted[field], f"signed control disagrees on {field}")
    audit(proof)
    subprocess.run([str(EXE), "verify", str(proof_path)], check=True, capture_output=True)
    print("RTX 4090 public-table evidence and historical signed control passed independent and native audits")


if __name__ == "__main__":
    main()
