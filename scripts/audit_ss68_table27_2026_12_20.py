"""Audit paired original signed SS-68 solves at two CUDA table sizes."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import re
import statistics
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss68-table27-2026-12-20"
ROUNDS = (34772212, 34801012, 34829812, 34858612, 34887412, 34916212, 34945012, 34973812)
DATES = tuple(f"2026-12-{day:02d}" for day in range(13, 21))
CUDA_BINARY_SHA256 = "0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7"
STDOUT_SHA256 = {
    28: "260cc778933598de7f29b15b82dea1ac2a616a3f04d1b3caabfe46c3db85a364",
    27: "df7ecfdae710a8201ca6c845c86441f7da505e603ad25d417e6698aeb99c9bf1",
}
PROOF_SHA256 = {
    27: (
        "d33311e01360a7272a78379c15e799b13e5d9ecf1e2881046d5f2c2d1dbeff81",
        "e875709346ae7a5ccb0d02ff4090fefe35c9b70a22b7c0441bc8fed6515374be",
        "2e4ccedf5f7455bb71f03a31b981610725b5baee73a74d9b18ad67ca8e935954",
        "17811d3b58373d28b6134e2123d93f1f5b90a9de6754e84f6259ce7b6d1028e4",
        "d83686a5a1a79e41e05ce011894b71d9df324a740349bbfb9a9c018f19405e80",
        "7579e501331efb8f35b6a501ff986f91a3e7c88e83d9c1024119e7d86975a16e",
        "d31510b8353be8694109391664bf4dfaaee6e648ca533037a3eb94e04720e5c8",
        "0006b4373f46de3cc62f4d915786c9cc7b1166f54790789b3c0f5d43bdd42671",
    ),
    28: (
        "d73fb6aaba69ede23767b0e157a838a0c583c2d75af1eef16c12200b60154c4e",
        "5b21a4ffc9deba9bc4b8c999f0eb3401db90f46f0e70d44c1256510782ceacad",
        "82a30fe741808533c0cc6a4cedfea69b17a9fb484cdd16f6bfb45fc693f44950",
        "052913a1598aa7530b8f2ce166de09d9848520f238413d7ee3c0b79ac48582d7",
        "d83686a5a1a79e41e05ce011894b71d9df324a740349bbfb9a9c018f19405e80",
        "7579e501331efb8f35b6a501ff986f91a3e7c88e83d9c1024119e7d86975a16e",
        "69bf155a614fdce830232148c2d819a1120f72ce5a27a653a65fc7824c6c51a4",
        "38037dae0572d0c4cc8cad092900ecbe833c4e89aba4d74230ffc191adad61de",
    ),
}
SIGNED_FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")


def check(binary: Path) -> dict:
    cases = {}
    for bits in (28, 27):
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
        if bits == 27:
            cache = json.loads((directory / "cache-prep.stdout.log").read_text(encoding="utf-8"))
            if (cache["cache_loaded"] is not False or cache["cache_verified"] is not True
                    or cache["curve"] != "ss-68" or cache["dp_bits"] != 8
                    or cache["stored_endpoints"] != 1 << bits or cache["table_slots"] != 1 << (bits + 1)
                    or cache["table_fill_percent"] != 50
                    or cache["cache_bytes"] != (1 << (bits + 1)) * 12 + 84
                    or PureWindowsPath(cache["table_cache"]).name != "ss-68-b27-dp8-fill50-v0.7.64.bin"):
                raise ValueError("bits27: verified public cache metadata mismatch")
        stdout = directory / "stdout.log"
        if hashlib.sha256(stdout.read_bytes()).hexdigest() != STDOUT_SHA256[bits]:
            raise ValueError(f"bits{bits}: raw online timings changed")
        rows = [json.loads(line) for line in stdout.read_text(encoding="utf-8").splitlines()]
        if len(rows) != len(ROUNDS):
            raise ValueError(f"bits{bits}: incomplete signed series")
        proofs = []
        for index, (round_number, row) in enumerate(zip(ROUNDS, rows, strict=True)):
            name = f"ss-68-{round_number}-jgajek.json"
            path = directory / name
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            if digest != PROOF_SHA256[bits][index]:
                raise ValueError(f"bits{bits}/{round_number}: proof bytes changed")
            proof = json.loads(path.read_text(encoding="utf-8"))
            outcome = json.loads((directory / f"ss-68-{round_number}-jgajek-outcome.json").read_text(encoding="utf-8"))
            if row != outcome or (PureWindowsPath(row["proof"]).name != name
                    or row["curve"] != "ss-68" or row["round"] != round_number
                    or row["status"] != "dry-run-verified" or row["receipt"] is not None
                    or row["backend"] != "cuda-precomputed" or row["error"] is not None
                    or row["submission_elapsed_seconds"] is not None
                    or not 0 < row["preparation_seconds"] < 300
                    or not 0 < row["post_beacon_proof_seconds"] <= row["online_elapsed_seconds"] < 1
                    or proof["curve_id"] != "ss-68" or proof["handle"] != "jgajek"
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

    for left, right in zip(cases[28][0], cases[27][0], strict=True):
        if any(left[field] != right[field] for field in SIGNED_FIELDS):
            raise ValueError(f"round {left['beacon']['round']}: different signed targets")

    return {
        "rounds": list(ROUNDS),
        "bits28_compute_ms": [proof["compute_ms"] for proof in cases[28][0]],
        "bits27_compute_ms": [proof["compute_ms"] for proof in cases[27][0]],
        "bits28_online_ms": [round(1000 * row["online_elapsed_seconds"], 3) for row in cases[28][1]],
        "bits27_online_ms": [round(1000 * row["online_elapsed_seconds"], 3) for row in cases[27][1]],
        "bits28_online_median_ms": round(1000 * statistics.median(row["online_elapsed_seconds"] for row in cases[28][1]), 3),
        "bits27_online_median_ms": round(1000 * statistics.median(row["online_elapsed_seconds"] for row in cases[27][1]), 3),
        "bits28_preparation_seconds": cases[28][1][0]["preparation_seconds"],
        "bits27_preparation_seconds": cases[27][1][0]["preparation_seconds"],
        "bits28_table_bytes": (1 << 29) * 12,
        "bits27_table_bytes": (1 << 28) * 12,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    print(json.dumps(check(parser.parse_args().binary), indent=2))
