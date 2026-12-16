"""Check the archived RTX 4090 cache-build and cache-reload proof pair."""

import hashlib
import json
import os
import subprocess
from pathlib import Path

from audit_ecdsa import audit, require


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs" / "benchmarks" / "precomp-cache-v3-2026-12-16"
MANIFEST = json.loads((EVIDENCE / "validation.json").read_text(encoding="utf-8"))
EXE = ROOT / "target" / "release" / ("ecdlp.exe" if os.name == "nt" else "ecdlp")


def check_proof(label):
    entry = MANIFEST[label]
    path = EVIDENCE / entry["proof"]
    data = path.read_bytes()
    require(hashlib.sha256(data).hexdigest() == entry["proof_sha256"], f"{label} proof digest changed")
    proof = json.loads(data)
    require(proof["curve_id"] == MANIFEST["curve"], f"{label} curve changed")
    require(proof["handle"] == MANIFEST["handle"], f"{label} handle changed")
    require(proof["beacon"]["round"] == MANIFEST["round"], f"{label} round changed")
    require(entry["preparation_seconds"] >= 0, f"{label} preparation time invalid")
    require(entry["online_complete_seconds"] > 0, f"{label} online time invalid")
    audit(proof)
    subprocess.run([str(EXE), "verify", str(path)], check=True, capture_output=True)
    return proof


def main():
    require(MANIFEST["cache"]["format"] == "ECDLPTB3", "wrong cache format")
    require(not MANIFEST["build"]["cache_loaded"], "build was not fresh")
    require(MANIFEST["reload"]["cache_loaded"], "reload did not load the cache")
    built = check_proof("build")
    reloaded = check_proof("reload")
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        require(built[field] == reloaded[field], f"build and reload disagree on {field}")
    print("RTX 4090 v3 cache build and reload proofs passed native and independent audits")


if __name__ == "__main__":
    main()
