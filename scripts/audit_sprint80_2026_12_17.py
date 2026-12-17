"""Audit the ECDLP-80 prepared midnight-sprint rehearsal on a signed target."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from audit_ecdsa import audit, require

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/sprint80-2026-12-17"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main(binary: Path) -> None:
    record = json.loads((EVIDENCE / "audited-result.json").read_text(encoding="utf-8"))
    proof_path = EVIDENCE / record["proof"]
    outcome_path = EVIDENCE / record["outcome"]
    require(sha256(proof_path) == record["proof_sha256"], "proof hash mismatch")
    require(sha256(outcome_path) == record["outcome_sha256"], "outcome hash mismatch")
    proof = json.loads(proof_path.read_text(encoding="utf-8"))
    outcome = json.loads(outcome_path.read_text(encoding="utf-8"))
    accepted_path = (EVIDENCE / record["same_target_accepted_proof"]).resolve()
    accepted = json.loads(accepted_path.read_text(encoding="utf-8"))
    require(proof["curve_id"] == record["curve"] == outcome["curve"], "curve mismatch")
    require(proof["beacon"]["round"] == record["round"] == outcome["round"], "round mismatch")
    require(outcome["status"] == "dry-run-verified", "not a completed offline solve")
    require(outcome["backend"] == "cuda-precomputed", "unexpected backend")
    require(outcome["receipt"] is None and not record["submitted"], "unexpected submission")
    require(outcome["preparation_seconds"] == record["cache_load_and_prewarm_seconds"], "preparation time mismatch")
    require(outcome["online_elapsed_seconds"] == record["beacon_to_saved_proof_seconds"], "online time mismatch")
    require(0 < proof["compute_ms"] <= 1000 * outcome["online_elapsed_seconds"], "invalid solve time")
    for key in ("curve_id", "handle", "beacon", "public_key_compressed", "message", "signature_hex"):
        require(proof[key] == accepted[key], f"signed identity differs: {key}")
    audit(proof)
    subprocess.run([str(binary), "verify", str(proof_path)], check=True, cwd=ROOT)
    print("Audited signed ECDLP-80 sprint rehearsal and matched accepted daily proof")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    main(parser.parse_args().binary.resolve())
