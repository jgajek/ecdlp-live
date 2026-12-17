"""Check the archived matched original-signed CUDA ECDLP-64 solves."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/benchmarks/cuda-orbit-prefix64-2026-12-17"


def check(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    record = json.loads((DATA / "results.json").read_text(encoding="utf-8"))
    check(len(record["runs"]) == 3, "expected three complete solves")
    check(
        [run["variant"] for run in record["runs"]]
        == ["baseline-first", "candidate", "baseline-repeat"],
        "unexpected solve order",
    )
    proof_identities = []
    operations = []
    for run in record["runs"]:
        proof_path = (DATA / run["proof"]).resolve()
        log_path = (DATA / run["stderr"]).resolve()
        for path, digest in (
            (proof_path, run["proof_sha256"]),
            (log_path, run["stderr_sha256"]),
        ):
            check(hashlib.sha256(path.read_bytes()).hexdigest() == digest, f"hash: {path}")
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        audit(proof)
        subprocess.run([str(args.binary), "verify", str(proof_path)], check=True)
        check(proof["curve_id"] == record["curve"], "curve mismatch")
        check(proof["handle"] == record["handle"], "handle mismatch")
        check(proof["beacon"]["round"] == record["round"], "round mismatch")
        check(proof["compute_ms"] == run["compute_ms"], "compute timer mismatch")
        check(proof["total_ops"] == run["total_ops"], "operation count mismatch")
        check(
            f"[cuda] fixed offline walk nonce: {record['walk_nonce']}"
            in log_path.read_text(encoding="utf-16"),
            "walk nonce missing from log",
        )
        proof_identities.append(
            (proof["beacon"], proof["public_key_compressed"], proof["message"], proof["signature_hex"])
        )
        operations.append(proof["total_ops"])
    check(len(set(map(repr, proof_identities))) == 1, "signed target differs")
    check(len(set(operations)) == 1, "matched solve operation count differs")
    print("Three complete signed CUDA orbit solves and archive hashes passed")


if __name__ == "__main__":
    main()
