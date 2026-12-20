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
CONTROL_BINARY_SHA256 = "9cf9278dfb19d829a06e05ea3149c910e1a12a267e53b2cfebc278b7a9ea180d"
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
CONTROL_FILES = {
    "proof.json": "cba57ddfb9c441b3ca4919dc82e10ae07544a9abd64863452b214a0fba00e88d",
    "results.json": "43d551ba0b406f6ab3472b15f586b4ee6860bab028e863b1343280c99a9715e5",
    "solve.stderr.log": "17f0d740cff0474676cd16c51746ed59d84ff3abe6ac11bbe341660b2b481b30",
    "solve.stdout.log": "34add57c94a2a12f18b33948994cd4c29f20504a90bb40db2a5aee8c96328c21",
    "verify.stderr.log": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    "verify.stdout.log": "6c3ac1063ec85dbe6b6cde88a5a498774bf0543751be8437d62b918918500546",
    "control-after-candidate.ps1": "f8403ac11d118dc853a4d4be6a3324129894b9dfaa4a40b386b32816a5ab5404",
    "control-watcher.log": "41f1455b8fe5269e6536751c6f6c32349cacc5e35b4f4fb5b6e807cded8643c3",
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def audit_evidence(verifier, candidate_binary=None, source_archive=None, control_binary=None):
    for name, expected in FILES.items():
        if digest(EVIDENCE / name) != expected:
            raise ValueError(f"candidate evidence hash mismatch: {name}")
    if candidate_binary and digest(candidate_binary) != BINARY_SHA256:
        raise ValueError("candidate binary hash mismatch")
    control_dir = EVIDENCE / "control"
    for name, expected in CONTROL_FILES.items():
        if digest(control_dir / name) != expected:
            raise ValueError(f"control evidence hash mismatch: {name}")
    if control_binary and digest(control_binary) != CONTROL_BINARY_SHA256:
        raise ValueError("control binary hash mismatch")
    if source_archive and digest(source_archive) != SOURCE_SHA256:
        raise ValueError("candidate source archive hash mismatch")

    proof = json.loads((EVIDENCE / "proof.json").read_text(encoding="utf-8"))
    result = json.loads((EVIDENCE / "results.json").read_text(encoding="utf-8-sig"))
    control_proof = json.loads((control_dir / "proof.json").read_text(encoding="utf-8"))
    control_result = json.loads((control_dir / "results.json").read_text(encoding="utf-8-sig"))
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
    if not (
        control_proof["schema"] == "ecdlp-participant/proof/v1"
        and control_proof["curve_id"] == control_result["curve"] == proof["curve_id"]
        and control_proof["handle"] == control_result["handle"] == proof["handle"]
        and control_proof["beacon"] == proof["beacon"]
        and control_proof["public_key_compressed"] == proof["public_key_compressed"]
        and control_proof["message"] == proof["message"]
        and control_proof["signature_hex"] == proof["signature_hex"]
        and control_proof["engine_revision"].endswith("+crandall-word-seeded-negation-v1")
        and control_result["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and control_result["status"] == "verified-native"
        and control_result["date"] == result["date"]
        and control_result["round"] == result["round"]
        and control_result["backend"] == result["backend"]
        and control_result["threads"] == proof["threads"]
        and control_result["binary_version"] == "ecdlp 0.7.65"
        and control_result["binary_sha256"] == CONTROL_BINARY_SHA256
        and control_result["beacon_sha256"] == BEACON_SHA256
        and control_result["proof_sha256"] == CONTROL_FILES["proof.json"]
        and control_result["reported_compute_ms"] == control_proof["compute_ms"]
        and control_result["solve_wall_seconds"] >= control_proof["compute_ms"] / 1000
        and control_proof["total_ops"] > 0
    ):
        raise ValueError("incomplete or mismatched signed control solve")
    audit(proof)
    audit(control_proof)
    for path in (EVIDENCE / "proof.json", control_dir / "proof.json"):
        subprocess.run([str(verifier), "verify", str(path)],
                       check=True, capture_output=True)
    candidate_rate = proof["total_ops"] / result["solve_wall_seconds"]
    control_rate = control_proof["total_ops"] / control_result["solve_wall_seconds"]
    return {
        "candidate_wall_seconds": result["solve_wall_seconds"],
        "candidate_operations": proof["total_ops"],
        "candidate_operations_per_second": candidate_rate,
        "control_wall_seconds": control_result["solve_wall_seconds"],
        "control_operations": control_proof["total_ops"],
        "control_operations_per_second": control_rate,
        "throughput_gain_percent": 100 * (candidate_rate / control_rate - 1),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True,
                        help="Trusted native proof verifier")
    parser.add_argument("--candidate-binary", type=Path,
                        help="Optional exact candidate executable to hash")
    parser.add_argument("--control-binary", type=Path,
                        help="Optional exact control executable to hash")
    parser.add_argument("--source", type=Path,
                        help="Optional exact candidate source archive to hash")
    args = parser.parse_args()
    result = audit_evidence(args.binary.resolve(),
                            args.candidate_binary.resolve() if args.candidate_binary else None,
                            args.source.resolve() if args.source else None,
                            args.control_binary.resolve() if args.control_binary else None)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
