"""Audit matched original signed small-curve CPU/CUDA sprint solves."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import re
import statistics
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/small-sprint-modes-2026-12-20"
ROUNDS = (34801012, 34829812, 34858612, 34887412, 34916212, 34945012, 34973812)
CURVES = ("ecdlp-36", "ss-36", "ecdlp-52", "ss-52")
CUDA_BINARY_SHA256 = "0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7"
RAW_TREE_SHA256 = "0bc72fe380ae69f46c94a923b4354d594e94c0ce0992ec36543bca82c85521cc"
SIGNED_FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")


def check(binary: Path) -> dict:
    expected = {f"{mode}.stderr.log" for mode in ("mixed", "gpu")}
    for mode in ("mixed", "gpu"):
        for curve in CURVES:
            for round_number in ROUNDS:
                name = f"{curve}-{round_number}-jgajek"
                expected.add(f"{mode}/{name}.json")
                expected.add(f"{mode}/{name}-outcome.json")
    found = {p.relative_to(EVIDENCE).as_posix() for p in EVIDENCE.rglob("*") if p.is_file()}
    found.discard("README.md")
    if found != expected:
        raise ValueError(f"raw evidence set mismatch: missing={expected - found}, extra={found - expected}")
    digest = hashlib.sha256()
    for name in sorted(expected):
        data = (EVIDENCE / name).read_bytes()
        digest.update(name.encode() + b"\0" + hashlib.sha256(data).digest())
    if digest.hexdigest() != RAW_TREE_SHA256:
        raise ValueError("raw proof, outcome or process-log bytes changed")

    times = {}
    signed = {}
    for mode in ("mixed", "gpu"):
        log = (EVIDENCE / f"{mode}.stderr.log").read_text(encoding="utf-8")
        expected_modes = (
            "cpu, cpu, cuda-bsgs, cuda-bsgs" if mode == "mixed"
            else "cuda-bsgs, cuda-bsgs, cuda-bsgs, cuda-bsgs"
        )
        match = re.fullmatch(
            rf"Public parameter preparation complete in ([0-9.]+)s: {expected_modes}\n", log
        )
        if not match or not 0 < float(match.group(1)) < 10:
            raise ValueError(f"{mode}: unexpected preparation log")
        preparation = float(match.group(1))
        for curve in CURVES:
            values = []
            for round_number in ROUNDS:
                name = f"{curve}-{round_number}-jgajek"
                proof_path = EVIDENCE / mode / f"{name}.json"
                outcome = json.loads((EVIDENCE / mode / f"{name}-outcome.json").read_text())
                proof = json.loads(proof_path.read_text())
                backend = "cpu" if mode == "mixed" and curve.endswith("36") else "cuda-bsgs"
                threads = 4 if backend == "cpu" else 32768
                if (outcome["curve"] != curve or outcome["round"] != round_number
                        or outcome["status"] != "dry-run-verified"
                        or outcome["backend"] != backend or outcome["receipt"] is not None
                        or outcome["error"] is not None
                        or outcome["submission_elapsed_seconds"] is not None
                        or PureWindowsPath(outcome["proof"]).name != f"{name}.json"
                        or abs(outcome["preparation_seconds"] - preparation) >= 0.002
                        or not 0 < outcome["post_beacon_proof_seconds"] < 1
                        or not outcome["post_beacon_proof_seconds"] <= outcome["online_elapsed_seconds"] < 1
                        or proof["curve_id"] != curve or proof["handle"] != "jgajek"
                        or proof["beacon"]["round"] != round_number
                        or proof["threads"] != threads
                        or proof["compute_ms"] > outcome["post_beacon_proof_seconds"] * 1000):
                    raise ValueError(f"{mode}/{name}: target, method or timer mismatch")
                signed_fields = tuple(proof[field] for field in SIGNED_FIELDS)
                if mode == "gpu" and signed[curve, round_number] != signed_fields:
                    raise ValueError(f"{name}: modes used different signed target or proof")
                signed[curve, round_number] = signed_fields
                audit(proof)
                verified = subprocess.run(
                    [str(binary), "verify", str(proof_path)],
                    capture_output=True, text=True, timeout=30, check=False,
                )
                if verified.returncode:
                    raise ValueError(f"{mode}/{name}: native verifier: {verified.stderr}")
                values.append(outcome["post_beacon_proof_seconds"] * 1000)
            times[mode, curve] = values

    return {
        "cuda_binary_sha256": CUDA_BINARY_SHA256,
        "verified_signed_proofs": len(ROUNDS) * len(CURVES) * 2,
        "rounds": ROUNDS,
        "median_post_beacon_proof_ms": {
            curve: {
                mode: round(statistics.median(times[mode, curve]), 3)
                for mode in ("mixed", "gpu")
            }
            for curve in CURVES
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(check(args.binary), indent=2))
