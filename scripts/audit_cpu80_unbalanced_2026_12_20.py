"""Audit the signed ECDLP-80 CPU limb-multiplication candidate evidence."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cpu80-unbalanced-2026-12-20"
BINARY_SHA256 = "91ab82498d9c403519688e16f8157a83fca984bbc59fb6f3371d62faecedb5fb"
SOURCE_SHA256 = "cb5c8e1357ee49dc0c6b1ed9a5ed14691f5b221109985236879981a880bc2b1a"
BEACON_SHA256 = "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080"
FILES = {
    "proof.json": "ded5e9f0678447f1741cdf629610cc04bbe4d31129b81607992b1bab16506515",
    "results.json": "e4392f092e3a228b68624508a118b87ab33797a444f39da5838a231a27bf3a50",
    "solve.stderr.log": "186b4ca4cb4518b8726f19177e9f48eaa3f90f5f3538ef3ef587d07c394bc7ee",
    "solve.stdout.log": "d5138aaa974966eeb6bf200a1b0b874ef60cba1e62a47ec1528edc91cf63442a",
    "verify.stderr.log": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    "verify.stdout.log": "6c3ac1063ec85dbe6b6cde88a5a498774bf0543751be8437d62b918918500546",
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def audit_evidence(verifier, candidate_binary=None, source_archive=None):
    for name, expected in FILES.items():
        if digest(EVIDENCE / name) != expected:
            raise ValueError(f"candidate evidence hash mismatch: {name}")
    if candidate_binary and digest(candidate_binary) != BINARY_SHA256:
        raise ValueError("candidate binary hash mismatch")
    if source_archive and digest(source_archive) != SOURCE_SHA256:
        raise ValueError("candidate source archive hash mismatch")

    proof = json.loads((EVIDENCE / "proof.json").read_text(encoding="utf-8"))
    result = json.loads((EVIDENCE / "results.json").read_text(encoding="utf-8-sig"))
    if not (
        proof["schema"] == "ecdlp-participant/proof/v1"
        and proof["curve_id"] == result["curve"] == "ecdlp-80"
        and proof["handle"] == result["handle"] == "jgajek"
        and proof["beacon"]["round"] == result["round"] == 34887412
        and proof["message"] == "ecdlp.live|v1|ecdlp-80|34887412|jgajek"
        and proof["engine_revision"].endswith("+crandall-word-seeded-negation-v1")
        and result["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and result["status"] == "verified-native"
        and result["date"] == "2026-12-17"
        and result["binary_version"] == "ecdlp 0.7.65"
        and result["binary_sha256"] == BINARY_SHA256
        and result["beacon_sha256"] == BEACON_SHA256
        and result["backend"] == "word-seeded-negation"
        and proof["threads"] == result["threads"] == 24
        and result["proof_sha256"] == FILES["proof.json"]
        and result["reported_compute_ms"] == proof["compute_ms"]
        and result["solve_wall_seconds"] >= proof["compute_ms"] / 1000
        and proof["total_ops"] > 0
    ):
        raise ValueError("incomplete or mismatched signed candidate solve")
    audit(proof)
    subprocess.run([str(verifier), "verify", str(EVIDENCE / "proof.json")],
                   check=True, capture_output=True)
    return {
        "wall_seconds": result["solve_wall_seconds"],
        "operations": proof["total_ops"],
        "operations_per_second": proof["total_ops"] / result["solve_wall_seconds"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True,
                        help="Trusted native proof verifier")
    parser.add_argument("--candidate-binary", type=Path,
                        help="Optional exact candidate executable to hash")
    parser.add_argument("--source", type=Path,
                        help="Optional exact candidate source archive to hash")
    args = parser.parse_args()
    result = audit_evidence(args.binary.resolve(),
                            args.candidate_binary.resolve() if args.candidate_binary else None,
                            args.source.resolve() if args.source else None)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
