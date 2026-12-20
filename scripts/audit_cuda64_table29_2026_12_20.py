"""Audit paired original signed ECDLP-64 solves at two CUDA table sizes."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import re
import statistics
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda64-table29-2026-12-20"
ROUNDS = (34801012, 34829812, 34858612, 34887412, 34916212, 34945012, 34973812)
DATES = tuple(f"2026-12-{day:02d}" for day in range(14, 21))
CUDA_BINARY_SHA256 = "0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7"
STDOUT_SHA256 = {
    28: "2cf59c4d7e3ba54495200a5701b7afe6e9064758c99dc59d442e84ddf732c4b9",
    29: "4211a13e3453dd6837fdb1af570152fd1f7d0d1e459d2b8c8c26144c7a262f48",
}
PROOF_SHA256 = {
    28: (
        "0c08dcb0df33126ce07bc83e592c4383f2ad5894b0919eda68f0bc31ebc61aac",
        "fa8634ff8fc9312e233b2fa43cac751b0e71e3eb447f7d946bc2bcb54dbac6a0",
        "157f6b9df3625e1e3f9e45df9e8d2076ff005164c00e2a214bbf0b02f4463079",
        "9c8dd941e57942b4cb7432edb2168fc095f2f0e6ae059b7e2a6665bdea1880fd",
        "29b6b23313b1dcd765619819a96070e8ccf3a21b81ccc8e272662040d8c56b77",
        "532380cfb7f5ec007ebae57b6082093490214511b70e4fc262f5bb2142afe000",
        "ffa4ff206de69014f7da8ee17bbf5540640ca72dd3068a32e069705cfcbcb92e",
    ),
    29: (
        "9c572775ce9968c36b7ebcf8c1672f048dba8496db6d3672464fa1c36c10761b",
        "fa8634ff8fc9312e233b2fa43cac751b0e71e3eb447f7d946bc2bcb54dbac6a0",
        "5ff87492be3aa4a7bac26bd50eaf1eb1f704f1c04282d46a28d2b789863bb1a9",
        "9c8dd941e57942b4cb7432edb2168fc095f2f0e6ae059b7e2a6665bdea1880fd",
        "005234dcfdf494d9cfe7d2e193776e73044274ddab2aac51c408d2c5690046d2",
        "c9093fb7fa2a4e8ce9d87eb2eec6856c9ac3fbc6e7be5b05a078e3a6e2c39827",
        "86cde302d952dda5c7412b6effa6765a6a2dc486fc81d9c6788951cf90ee2835",
    ),
}
SIGNED_FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")


def check(binary: Path) -> dict:
    cases = {}
    for bits in (28, 29):
        directory = EVIDENCE / f"bits{bits}"
        meta = json.loads((directory / "meta.json").read_text(encoding="utf-8-sig"))
        if (meta["exit"] != 0 or meta["binary_sha256"] != CUDA_BINARY_SHA256
                or meta["table_bits"] != bits or meta["fill_percent"] != 50
                or meta["gpu_threads"] != 65536 or tuple(meta["dates"]) != DATES):
            raise ValueError(f"bits{bits}: process, binary or experiment identity mismatch")
        stderr = (directory / "stderr.log").read_text(encoding="utf-8")
        progress = re.findall(r"Public generator preprocessing: \d+/(\d+) endpoints", stderr)
        if not progress or any(int(value) != 1 << bits for value in progress):
            raise ValueError(f"bits{bits}: wrong public endpoint count")
        if bits == 29:
            cache = json.loads((directory / "cache-prep.stdout.log").read_text(encoding="utf-8"))
            if (cache["cache_loaded"] is not False or cache["cache_verified"] is not True
                    or cache["curve"] != "ecdlp-64" or cache["dp_bits"] != 9
                    or cache["stored_endpoints"] != 1 << bits or cache["table_slots"] != 1 << (bits + 1)
                    or cache["table_fill_percent"] != 50
                    or cache["cache_bytes"] != (1 << (bits + 1)) * 12 + 84
                    or PureWindowsPath(cache["table_cache"]).name != "ecdlp-64-b29-dp9-fill50-v0.7.64.bin"):
                raise ValueError("bits29: verified public cache metadata mismatch")
        stdout = directory / "stdout.log"
        if hashlib.sha256(stdout.read_bytes()).hexdigest() != STDOUT_SHA256[bits]:
            raise ValueError(f"bits{bits}: raw online timings changed")
        rows = [json.loads(line) for line in stdout.read_text(encoding="utf-8").splitlines()]
        if len(rows) != len(ROUNDS):
            raise ValueError(f"bits{bits}: incomplete signed series")
        proofs = []
        for index, (round_number, row) in enumerate(zip(ROUNDS, rows, strict=True)):
            name = f"ecdlp-64-{round_number}-jgajek.json"
            path = directory / name
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            if digest != PROOF_SHA256[bits][index]:
                raise ValueError(f"bits{bits}/{round_number}: proof bytes changed")
            proof = json.loads(path.read_text(encoding="utf-8"))
            outcome = json.loads((directory / f"ecdlp-64-{round_number}-jgajek-outcome.json").read_text(encoding="utf-8"))
            if row != outcome or (PureWindowsPath(row["proof"]).name != name
                    or row["curve"] != "ecdlp-64" or row["round"] != round_number
                    or row["status"] != "dry-run-verified" or row["receipt"] is not None
                    or row["backend"] != "cuda-precomputed" or row["error"] is not None
                    or row["submission_elapsed_seconds"] is not None
                    or not 0 < row["preparation_seconds"] < 300
                    or not 0 < row["post_beacon_proof_seconds"] <= row["online_elapsed_seconds"] < 1
                    or proof["curve_id"] != "ecdlp-64" or proof["handle"] != "jgajek"
                    or proof["threads"] != 65536 or proof["beacon"]["round"] != round_number):
                raise ValueError(f"bits{bits}/{round_number}: target or outcome mismatch")
            elapsed_ms = 1000 * row["online_elapsed_seconds"]
            if not (0 < proof["compute_ms"] <= elapsed_ms < proof["compute_ms"] + 20):
                raise ValueError(f"bits{bits}/{round_number}: proof and online timers disagree")
            audit(proof)
            verified = subprocess.run(
                [str(binary), "verify", str(path)], capture_output=True,
                text=True, timeout=30, check=False,
            )
            if verified.returncode:
                raise ValueError(f"bits{bits}/{round_number}: native verifier: {verified.stderr}")
            proofs.append(proof)
        cases[bits] = (proofs, rows)

    for left, right in zip(cases[28][0], cases[29][0], strict=True):
        if any(left[field] != right[field] for field in SIGNED_FIELDS):
            raise ValueError(f"round {left['beacon']['round']}: different signed targets")

    return {
        "rounds": list(ROUNDS),
        "bits28_compute_ms": [proof["compute_ms"] for proof in cases[28][0]],
        "bits29_compute_ms": [proof["compute_ms"] for proof in cases[29][0]],
        "bits28_online_ms": [round(1000 * row["online_elapsed_seconds"], 3) for row in cases[28][1]],
        "bits29_online_ms": [round(1000 * row["online_elapsed_seconds"], 3) for row in cases[29][1]],
        "bits28_online_median_ms": round(1000 * statistics.median(row["online_elapsed_seconds"] for row in cases[28][1]), 3),
        "bits29_online_median_ms": round(1000 * statistics.median(row["online_elapsed_seconds"] for row in cases[29][1]), 3),
        "bits28_preparation_seconds": cases[28][1][0]["preparation_seconds"],
        "bits29_preparation_seconds": cases[29][1][0]["preparation_seconds"],
        "bits28_table_bytes": (1 << 29) * 12,
        "bits29_table_bytes": (1 << 30) * 12,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    print(json.dumps(check(parser.parse_args().binary), indent=2))
