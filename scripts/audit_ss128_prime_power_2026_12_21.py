"""Audit both signed SS-128 squared-prime quartic descent comparisons."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-prime-power-2026-12-21"
RUNS = {
    "initial": "ca0b6a0a65e77bdeb26a8a61921ec910a484099f6a68f26d10784546d2100e40",
    "optimized": "6f83632a66d15b9eeaed541b0b483b29692a702b951702c776be5c2530c153af",
}
FOREST_SHA256 = "4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f"
LOGS_SHA256 = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"


def check(binary: Path) -> None:
    for run, expected_binary_hash in RUNS.items():
        directory = EVIDENCE / run
        for date in ("2026-12-20", "2026-12-21"):
            original = json.loads(
                (EVIDENCE / f"{date}-original-proof.json").read_text(encoding="utf-8-sig")
            )
            audit(original)
            results = {}
            for variant in ("baseline", "prime-power"):
                stem = f"{date}-{variant}"
                result = json.loads(
                    (directory / f"{stem}-result.json").read_text(encoding="utf-8-sig")
                )
                proof_path = directory / f"{stem}-proof.json"
                proof_bytes = proof_path.read_bytes()
                proof = json.loads(proof_bytes)
                lines = (directory / f"{stem}-solve.stderr.log").read_text(
                    encoding="utf-8"
                ).splitlines()
                search = [
                    json.loads(line.removeprefix("Curve-log search: "))
                    for line in lines
                    if line.startswith("Curve-log search: ")
                ]
                phase = [
                    json.loads(line.removeprefix("Quartic phase profile: "))
                    for line in lines
                    if line.startswith("Quartic phase profile: ")
                ]
                if (result["date"], result["variant"], result["prime_power_enabled"]) != (
                    date,
                    variant,
                    "1" if variant == "prime-power" else "0",
                ):
                    raise ValueError(f"{run}/{stem}: wrong variant")
                if (
                    result["binary_sha256"],
                    result["forest_sha256"],
                    result["field_logs_sha256"],
                ) != (expected_binary_hash, FOREST_SHA256, LOGS_SHA256):
                    raise ValueError(f"{run}/{stem}: wrong binary, forest, or logs")
                if hashlib.sha256(proof_bytes).hexdigest() != result["proof_sha256"]:
                    raise ValueError(f"{run}/{stem}: proof digest changed")
                if (
                    proof["curve_id"],
                    proof["handle"],
                    proof["compute_ms"],
                    result["threads"],
                    result["affinity_mask"],
                    result["bn96_active_at_start"],
                ) != (
                    "ss-128",
                    "jgajek",
                    result["compute_ms"],
                    16,
                    "0x0000ffff",
                    True,
                ):
                    raise ValueError(f"{run}/{stem}: identity or placement changed")
                for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
                    if proof[field] != original[field]:
                        raise ValueError(f"{run}/{stem}: original signed target differs on {field}")
                if len(search) != 1 or len(phase) != 1 or (
                    search[0]["trials"] != result["trials"]
                    or search[0]["field_logs_sha256"] != LOGS_SHA256
                    or phase[0] != result["phase"]
                    or result["trials"][0] != 0
                    or result["trials"][1] <= 0
                ):
                    raise ValueError(f"{run}/{stem}: search telemetry changed")
                audit(proof)
                verified = subprocess.run(
                    [str(binary), "verify", str(proof_path)],
                    capture_output=True,
                    text=True,
                    timeout=30,
                    check=False,
                )
                if verified.returncode:
                    raise ValueError(f"{run}/{stem}: native verification failed: {verified.stderr}")
                results[variant] = result
            baseline, candidate = results["baseline"], results["prime-power"]
            rate_before = baseline["trials"][1] / baseline["compute_ms"]
            rate_after = candidate["trials"][1] / candidate["compute_ms"]
            basis_before = baseline["phase"]["basis_ns"] / baseline["trials"][1]
            basis_after = candidate["phase"]["basis_ns"] / candidate["trials"][1]
            print(
                f"{run} {date}: two original signed solves audited; "
                f"trial rate {rate_after / rate_before - 1:+.3%}; "
                f"basis cost per trial {basis_after / basis_before - 1:+.3%}"
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary.resolve())
