"""Verify archived, complete signed CUDA prefix-layout comparisons."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda-prefix7-2026-12-15"
RELEASE_SHA = "ca6e2a3029f95f8005179ba826cb811a08a4288b55dc71ea798987932bd574b6"
BRANCH_SHA = "11e3908134767c894839e0ccd3b012b2e99365054e08fcbe8d3640095fb2ee26"
SPLIT_SHA = "814f331ffed11f6933f1e58c8fbc4be0357cfc020769df6dec0de4b91d32778d"
PAIRS = {
    "branch": (("baseline", RELEASE_SHA), ("candidate", BRANCH_SHA)),
    "split": (("baseline", RELEASE_SHA), ("candidate", SPLIT_SHA)),
    "reverse": (("candidate", SPLIT_SHA), ("baseline", RELEASE_SHA)),
}


def check(binary: Path) -> None:
    identities = set()
    for pair, expected_rows in PAIRS.items():
        report = json.loads((EVIDENCE / pair / "results.json").read_text(encoding="utf-8-sig"))
        if len(report) != 2:
            raise ValueError(f"{pair}: expected two complete solves")
        for index, (row, (variant, binary_sha)) in enumerate(zip(report, expected_rows)):
            if row["index"] != index or row["variant"] != variant:
                raise ValueError(f"{pair}: unexpected run order")
            if row["binary_sha256"] != binary_sha:
                raise ValueError(f"{pair}/{variant}: binary hash mismatch")
            if any(row[key] <= 0 for key in ("wall_ms", "proof_compute_ms", "proof_total_ops")):
                raise ValueError(f"{pair}/{variant}: incomplete timed solve")
            proof_path = EVIDENCE / pair / f"{index}-{variant}" / "proof.json"
            proof_bytes = proof_path.read_bytes()
            if hashlib.sha256(proof_bytes).hexdigest() != row["proof_sha256"]:
                raise ValueError(f"{pair}/{variant}: proof hash mismatch")
            proof = json.loads(proof_bytes)
            if (proof["curve_id"], proof["handle"], proof["beacon"]["round"]) != (
                "ecdlp-80", "jgajek", 34829812
            ):
                raise ValueError(f"{pair}/{variant}: signed target mismatch")
            if (proof["compute_ms"], proof["total_ops"]) != (
                row["proof_compute_ms"], row["proof_total_ops"]
            ):
                raise ValueError(f"{pair}/{variant}: metrics differ from proof")
            identities.add((proof["public_key_compressed"], proof["signature_hex"]))
            audit(proof)
            verified = subprocess.run(
                [str(binary), "verify", str(proof_path)],
                capture_output=True, text=True, timeout=20, check=False,
            )
            if verified.returncode:
                raise ValueError(f"{pair}/{variant}: native verifier failed: {verified.stderr}")
    if len(identities) != 1:
        raise ValueError("repeated solves do not reproduce the same signed target")
    print("Six archived ECDLP-80 CUDA proofs passed hashes, native and independent audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
