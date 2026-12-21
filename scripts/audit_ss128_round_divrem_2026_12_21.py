"""Independently check complete signed SS-128 exact-rounding proofs."""

import hashlib
import argparse
import json
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from audit_ecdsa import audit  # noqa: E402


HERE = ROOT / "docs/benchmarks/ss128-round-divrem-2026-12-21"
ORIGINAL = ROOT / "docs/benchmarks/ss128-symmetric-gram-2026-12-21"
BINARIES = {
    "baseline": "f40d472ffefeae99cdc93be2fad5075b8503b8ad640c308cf3774d99040d3911",
    "candidate": "c5dc90bdd797dd0cb104b68b225ba0eb97f5634ea28e14b17364f5275ed1ad0e",
}
FOREST_HASH = "4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f"
LOGS_HASH = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check(dates: tuple[str, ...], binary: Path, require_matching_binary: bool) -> None:
    manifest = json.loads((HERE / "manifest.json").read_text(encoding="utf-8-sig"))
    if (manifest["last_result"], manifest["baseline_sha256"],
            manifest["candidate_sha256"], manifest["run_sha256"]) != (
                0, BINARIES["baseline"], BINARIES["candidate"],
                digest(HERE / "run.ps1")):
        raise ValueError("completed task or pinned executable/script hashes mismatch")
    if require_matching_binary and digest(binary) != BINARIES["candidate"]:
        raise ValueError("native verification executable does not match candidate hash")
    for date in dates:
        original = json.loads((ORIGINAL / f"{date}-original-proof.json").read_text(encoding="utf-8-sig"))
        audit(original)
        results = {}
        for variant, binary_hash in BINARIES.items():
            stem = f"{date}-{variant}"
            case = HERE / stem
            result = json.loads((case / "result.json").read_text(encoding="utf-8-sig"))
            proof_path = case / "proof.json"
            proof = json.loads(proof_path.read_text(encoding="utf-8-sig"))
            lines = (case / "solve.stderr.log").read_text(encoding="utf-8-sig").splitlines()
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
                    result["threads"], result["affinity_mask"],
                    result["ecdlp96_active_at_start"]) != (
                        "ss-128", "jgajek", result["compute_ms"], 16, "0x0000ffff", True):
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
              f"lattice basis work/trial {basis_after / basis_before - 1:+.3%}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--date", choices=("2026-12-20", "2026-12-21"))
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--require-matching-binary", action="store_true")
    args = parser.parse_args()
    check((args.date,) if args.date else ("2026-12-20", "2026-12-21"),
          args.binary.resolve(), args.require_matching_binary)
