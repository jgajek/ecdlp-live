"""Audit two complete signed CUDA solves with identical offline walk nonces."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/validation/cuda-fixed-nonce-2026-12-17"
ACCEPTED = ROOT / "docs/benchmarks/daily-2026-12-17/ecdlp-36-34887412-jgajek.json"


def check(binary: Path) -> None:
    record = json.loads((EVIDENCE / "results.json").read_text(encoding="utf-8"))
    identity = (
        record["schema"], record["date"], record["round"], record["curve"],
        record["handle"], record["binary_sha256"], record["beacon_sha256"],
        record["backend"], record["gpu_threads"], record["dp_bits"],
        record["max_points"], record["max_seconds"], record["walk_nonce"],
        record["checkpoint"], record["submitted"], len(record["runs"]),
    )
    expected = (
        "ecdlp-participant/cuda-fixed-nonce-signed-validation/v1", "2026-12-17",
        34887412, "ecdlp-36", "jgajek",
        "b63fcf007387d073b496fb0cee208c2861b297985bcf802e0e749611fa9e2dde",
        "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080",
        "cuda-mont96-v2-l2", 131072, 5, 500000, 120, 20261217, None, False, 2,
    )
    if identity != expected:
        raise ValueError("fixed-nonce signed validation identity changed")
    accepted = json.loads(ACCEPTED.read_bytes())
    shared_fields = (
        "curve_id", "handle", "beacon", "public_key_compressed", "message",
        "signature_hex",
    )
    for index, row in enumerate(record["runs"], 1):
        proof_path = EVIDENCE / row["proof"]
        stderr_path = EVIDENCE / row["stderr"]
        if (proof_path.name, stderr_path.name) != (
            f"proof-{index}.json", f"solve-{index}.stderr.log"
        ):
            raise ValueError("unexpected validation artifact path")
        if hashlib.sha256(proof_path.read_bytes()).hexdigest() != row["proof_sha256"]:
            raise ValueError(f"run {index}: proof hash changed")
        stderr = stderr_path.read_bytes()
        if hashlib.sha256(stderr).hexdigest() != row["stderr_sha256"] or (
            b"[cuda] fixed offline walk nonce: 20261217" not in stderr
        ):
            raise ValueError(f"run {index}: nonce-bearing log changed")
        proof = json.loads(proof_path.read_bytes())
        if any(proof[field] != accepted[field] for field in shared_fields) or (
            proof["compute_ms"], proof["total_ops"], proof["threads"],
            proof["engine_revision"], proof["beacon"]["round"],
        ) != (
            row["compute_ms"], row["total_ops"], 131072,
            "07a74e0560607149c665a9707ae038b182574a82+cuda-mont96-v2",
            34887412,
        ):
            raise ValueError(f"run {index}: proof differs from accepted signed target")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(proof_path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"run {index}: native verification failed: {verified.stderr}")
    if [row["total_ops"] for row in record["runs"]] != [2097152, 2097152]:
        raise ValueError("fixed-nonce walks diverged in complete signed solves")
    print("Two fixed-nonce signed ECDLP-36 solves passed native and independent audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
