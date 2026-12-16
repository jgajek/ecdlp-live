"""Check the archived RTX 4090 cache-build and cache-reload proof pair."""

import hashlib
import json
import os
import subprocess
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs" / "benchmarks" / "precomp-cache-v3-2026-12-16"
MANIFEST = json.loads((EVIDENCE / "validation.json").read_text(encoding="utf-8"))
EXE = ROOT / "target" / "release" / ("ecdlp.exe" if os.name == "nt" else "ecdlp")


def check_proof(label):
    entry = MANIFEST[label]
    path = EVIDENCE / entry["proof"]
    data = path.read_bytes()
    assert hashlib.sha256(data).hexdigest() == entry["proof_sha256"]
    proof = json.loads(data)
    assert proof["curve_id"] == MANIFEST["curve"]
    assert proof["handle"] == MANIFEST["handle"]
    assert proof["beacon"]["round"] == MANIFEST["round"]
    assert entry["preparation_seconds"] >= 0
    assert entry["online_complete_seconds"] > 0
    audit(proof)
    subprocess.run([str(EXE), "verify", str(path)], check=True, capture_output=True)
    return proof


def main():
    assert MANIFEST["cache"]["format"] == "ECDLPTB3"
    assert not MANIFEST["build"]["cache_loaded"]
    assert MANIFEST["reload"]["cache_loaded"]
    built = check_proof("build")
    reloaded = check_proof("reload")
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        assert built[field] == reloaded[field], field
    print("RTX 4090 v3 cache build and reload proofs passed native and independent audits")


if __name__ == "__main__":
    main()
