"""Raise a stopped CUDA-96 checkpoint's distinguished-point threshold.

The output is a new, independently loadable checkpoint. The source is never
modified; records that fail the stronger mask are necessarily discarded.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path

from merge_cuda96_checkpoints import compact, load, validate_entry


def rebase(source: Path, destination: Path, dp_bits: int) -> dict:
    if source.resolve() == destination.resolve() or destination.exists():
        raise ValueError("output must be a new path distinct from the source")
    snapshot, source_sha256 = load(source)
    if not snapshot["dp_bits"] < dp_bits <= 30:
        raise ValueError("new dp-bits must be higher than the source and at most 30")
    seen = set()
    kept = []
    for index, entry in enumerate(snapshot["entries"]):
        try:
            key = validate_entry(entry, snapshot["dp_bits"])
        except ValueError as error:
            raise ValueError(f"source entry {index}: {error}") from error
        if key in seen:
            raise ValueError(f"duplicate source record at {index}")
        seen.add(key)
        if entry["x"][0] & ((1 << dp_bits) - 1) == 0:
            kept.append(entry)
    if not kept:
        raise ValueError("stronger mask retained no points")
    result = dict(snapshot)
    result["dp_bits"] = dp_bits
    result["entries"] = kept
    digest = hashlib.sha256(compact(result)).hexdigest()
    output = compact({"snapshot": result, "sha256": digest})
    if len(output) > 1024**3:
        raise ValueError("output exceeds native 1 GiB limit")
    pending = destination.with_name(destination.name + ".pending")
    with pending.open("xb") as file:
        file.write(output)
        file.flush()
        os.fsync(file.fileno())
    pending.rename(destination)
    return {"source": str(source), "source_sha256": source_sha256,
            "out": str(destination), "sha256": digest,
            "old_dp_bits": snapshot["dp_bits"], "dp_bits": dp_bits,
            "source_entries": len(seen), "retained_entries": len(kept),
            "ops": result["ops"], "compute_ms": result["compute_ms"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--dp-bits", type=int, required=True)
    args = parser.parse_args()
    print(json.dumps(rebase(args.source, args.out, args.dp_bits), indent=2))


if __name__ == "__main__":
    main()
