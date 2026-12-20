"""Check archived RTX 4090 co-resident sprint preparation snapshots."""

import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/validation/cuda-sprint-memory-2026-12-20"
CUDA_BINARY_SHA256 = "0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7"
ROUND_MARKER = "Record sprint armed for 2026-12-21 00:00:00 UTC, round 35002612, handle jgajek"


def check() -> dict:
    free = {}
    for bits in (28, 27):
        directory = EVIDENCE / f"ss68-bits{bits}"
        meta = json.loads((directory / "meta.json").read_text(encoding="utf-8-sig"))
        if (meta["binary_sha256"] != CUDA_BINARY_SHA256
                or meta["table_bits_64"] != 29 or meta["table_bits_68"] != bits
                or meta["modes"] != ["small", "ecdlp-64", "ss-68"]):
            raise ValueError(f"bits{bits}: experiment identity mismatch")
        memory = [int(value.strip()) for value in meta["memory_csv"].split(",")]
        if len(memory) != 4 or memory[0] != 24564 or memory[1] <= 0 or memory[2] <= 0:
            raise ValueError(f"bits{bits}: malformed RTX 4090 memory snapshot")
        for mode in meta["modes"]:
            stderr = (directory / f"{mode}.stderr.log").read_text(encoding="utf-8")
            if "Public parameter preparation complete" not in stderr or ROUND_MARKER not in stderr:
                raise ValueError(f"bits{bits}/{mode}: process did not arm for the expected round")
            if mode == "ecdlp-64" and "ecdlp-64-b29-dp9-fill50-v0.7.64.bin" not in stderr:
                raise ValueError(f"bits{bits}: wrong ECDLP-64 cache")
            if mode == "ss-68" and f"ss-68-b{bits}-dp8-fill50-" not in stderr:
                raise ValueError(f"bits{bits}: wrong SS-68 cache")
            if (directory / f"{mode}.stdout.log").read_text(encoding="utf-8").strip():
                raise ValueError(f"bits{bits}/{mode}: unexpected proof or submission output")
        free[bits] = memory[2]
    if free[28] != 335 or free[27] != 3407 or free[27] - free[28] != 3072:
        raise ValueError("co-resident memory difference does not match the archived trial")
    return {"round": 35002612, "ss68_bits28_free_mib": free[28], "ss68_bits27_free_mib": free[27]}


if __name__ == "__main__":
    print(json.dumps(check(), indent=2))
