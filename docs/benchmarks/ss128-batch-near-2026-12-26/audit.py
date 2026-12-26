"""Audit six complete signed SS-128 nearby cofactor-batch comparisons."""

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from audit_ecdsa import audit as audit_signature  # noqa: E402


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def sha256(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def tagged_line(path: Path, prefix: str) -> dict:
    lines = [line.removeprefix(prefix) for line in path.read_text().splitlines()
             if line.startswith(prefix)]
    require(len(lines) == 1, f"expected one {prefix} in {path}")
    return json.loads(lines[0])


def audit(binary: Path | None) -> None:
    if binary is not None:
        binary = binary.resolve()
    manifest = json.loads((HERE / "manifest.json").read_text())
    require(manifest["schema"] == "ecdlp-participant/ss128-batch-near-comparison/v1",
            "wrong evidence schema")
    require(manifest["source_commit"] ==
            "3199a244582976ef54a46af67e687a457f0bbf2d", "wrong source base")
    require(sha256(HERE / "source.patch") == manifest["source_patch_sha256"],
            "source patch hash mismatch")
    for name, expected in manifest["files"].items():
        path = (HERE / name).resolve()
        require(path.is_relative_to(HERE), f"file escaped evidence directory: {name}")
        require(sha256(path) == expected, f"evidence hash mismatch: {name}")

    totals = {mode: {"trials": 0, "compute_ms": 0} for mode in ("12", "16", "20")}
    for date in ("2026-12-22", "2026-12-24"):
        accepted = json.loads((ROOT / "docs" / "benchmarks" /
                               "ss128-cofactor-batch-2026-12-26" / "evidence" /
                               date / "16" / "proof.json").read_text())
        for mode in ("12", "16", "20"):
            case = HERE / "evidence" / date / mode
            proof_path = case / "proof.json"
            proof = json.loads(proof_path.read_text())
            result = json.loads((case / "result.json").read_text())
            stderr = case / "stderr.log"
            require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek",
                    f"wrong signed curve or handle: {date} {mode}")
            audit_signature(proof)
            if binary is not None:
                subprocess.run([str(binary), "verify", str(proof_path)],
                               check=True, stdout=subprocess.DEVNULL)
            for key in ("beacon", "public_key_compressed", "signature_hex", "message"):
                require(proof[key] == accepted[key],
                        f"signed target differs from accepted proof: {date} {mode} {key}")
            require(result["date"] == date and result["mode"] == mode,
                    f"wrong result identity: {date} {mode}")
            require(result["compute_ms"] == proof["compute_ms"] and
                    result["proof_sha256"] == sha256(proof_path) and
                    result["stderr_sha256"] == sha256(stderr),
                    f"result/proof digest mismatch: {date} {mode}")
            require(result["executable_sha256"] ==
                    manifest["experimental_executable_sha256"],
                    f"wrong executable hash: {date} {mode}")
            search = tagged_line(stderr, "Curve-log search: ")
            phase = tagged_line(stderr, "Quartic phase profile: ")
            require(search["method"] == "tate-dual-side-smooth-lift/v1" and
                    result["target_trials"] == search["trials"][1] and
                    result["completed_families"] == phase["completed_families"] and
                    result["basis_ns"] == phase["basis_ns"] and
                    result["cofactor_ns"] == phase["cofactors_ns"],
                    f"phase trace mismatch: {date} {mode}")
            require(result["target_trials"] > 0 and result["compute_ms"] > 0,
                    f"missing completed target search: {date} {mode}")
            totals[mode]["trials"] += result["target_trials"]
            totals[mode]["compute_ms"] += result["compute_ms"]
            rate = result["target_trials"] * 1000 / result["compute_ms"]
            print(f"{date} batch {mode}: {result['compute_ms']} ms, {rate:.0f} trials/s")

    rates = {mode: row["trials"] * 1000 / row["compute_ms"]
             for mode, row in totals.items()}
    for mode in ("12", "16", "20"):
        print(f"two-target batch {mode}: {rates[mode]:.0f} trials/s")
    print(f"batch 20 versus 16: {(rates['20'] / rates['16'] - 1) * 100:+.2f}%")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path)
    args = parser.parse_args()
    audit(args.binary)
