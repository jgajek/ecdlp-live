"""Independently check complete signed SS-128 Gram-suffix comparison proofs."""

import hashlib
import argparse
import json
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from audit_ecdsa import audit  # noqa: E402


HERE = ROOT / "docs/benchmarks/ss128-gram-suffix-2026-12-21"
ORIGINAL = ROOT / "docs/benchmarks/ss128-symmetric-gram-2026-12-21"
BINARIES = {
    "baseline": "8733e68449a4efabb0a2cec91304d204f62ca97de7b12e4841ed508c6394c304",
    "candidate": "0ed5801183c38a6f2c7fba45a6088dd48b8ec8fc070ea975fe514e9910773821",
}
FOREST_HASH = "4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f"
LOGS_HASH = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check(dates: tuple[str, ...], binary: Path) -> None:
    for date in dates:
        original = json.loads((ORIGINAL / f"{date}-original-proof.json").read_text(encoding="utf-8-sig"))
        audit(original)
        results = {}
        for variant, binary_hash in BINARIES.items():
            stem = f"{date}-{variant}"
            result = json.loads((HERE / f"{stem}-result.json").read_text(encoding="utf-8-sig"))
            proof_path = HERE / f"{stem}-proof.json"
            proof = json.loads(proof_path.read_text(encoding="utf-8-sig"))
            lines = (HERE / f"{stem}-solve.stderr.log").read_text(encoding="utf-8-sig").splitlines()
            search = [json.loads(line.removeprefix("Curve-log search: "))
                      for line in lines if line.startswith("Curve-log search: ")]
            phase = [json.loads(line.removeprefix("Quartic phase profile: "))
                     for line in lines if line.startswith("Quartic phase profile: ")]
            if (result["date"], result["variant"], result["binary_sha256"],
                    result["forest_sha256"], result["field_logs_sha256"]) != (
                        date, variant, binary_hash, FOREST_HASH, LOGS_HASH):
                raise ValueError(f"identity or certified input mismatch: {stem}")
            if digest(proof_path) != result["proof_sha256"]:
                raise ValueError(f"proof digest mismatch: {stem}")
            if (proof["curve_id"], proof["handle"], proof["compute_ms"],
                    result["threads"], result["affinity_mask"]) != (
                        "ss-128", "jgajek", result["compute_ms"], 16, "0x0000ffff"):
                raise ValueError(f"solve identity or placement mismatch: {stem}")
            for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
                if proof[field] != original[field]:
                    raise ValueError(f"target differs from original on {field}: {stem}")
            if len(search) != 1 or len(phase) != 1 or (
                search[0]["trials"] != result["trials"] or
                search[0]["field_logs_sha256"] != LOGS_HASH or
                phase[0] != result["phase"] or
                result["trials"][0] != 0 or result["trials"][1] <= 0
            ):
                raise ValueError(f"telemetry mismatch: {stem}")
            audit(proof)
            verified = subprocess.run(
                [str(binary), "verify", str(proof_path)], capture_output=True,
                text=True, timeout=30, check=False,
            )
            if verified.returncode:
                raise ValueError(f"native verification failed: {stem}: {verified.stderr}")
            results[variant] = result
        baseline, candidate = results["baseline"], results["candidate"]
        rate_before = baseline["trials"][1] / baseline["compute_ms"]
        rate_after = candidate["trials"][1] / candidate["compute_ms"]
        basis_before = baseline["phase"]["basis_ns"] / baseline["trials"][1]
        basis_after = candidate["phase"]["basis_ns"] / candidate["trials"][1]
        print(f"{date}: two signed proofs independently audited; "
              f"trial rate {rate_after / rate_before - 1:+.3%}; "
              f"basis cost/trial {basis_after / basis_before - 1:+.3%}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--date", choices=("2026-12-20", "2026-12-21"))
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    check((args.date,) if args.date else ("2026-12-20", "2026-12-21"), args.binary.resolve())
