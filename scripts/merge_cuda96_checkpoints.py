"""Validate and merge compatible CUDA distinguished-point checkpoints.

This is checkpoint maintenance, not a discrete-log solver. It never modifies
its inputs and refuses malformed, incompatible, or colliding records.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path


P = 2**96 - 17
A = 2**96 - 20
B = 73
N = 0xFFFFFFFFFFFFC9E15E67DB59
R_INV = pow(17, -1, P)
SCHEMA = "ecdlp-participant/cuda-mont96/v1"


def compact(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def integer(limbs):
    if not isinstance(limbs, list) or len(limbs) != 3 or any(
        not isinstance(x, int) or isinstance(x, bool) or x < 0 or x >= 2**32
        for x in limbs
    ):
        raise ValueError("invalid 96-bit limbs")
    return limbs[0] | limbs[1] << 32 | limbs[2] << 64


def load(path):
    raw = path.read_bytes()
    if len(raw) > 1024**3:
        raise ValueError(f"{path}: exceeds native 1 GiB limit")
    envelope = json.loads(raw)
    if set(envelope) != {"snapshot", "sha256"}:
        raise ValueError(f"{path}: invalid envelope")
    snapshot = envelope["snapshot"]
    if set(snapshot) != {"schema", "curve", "target", "seed", "dp_bits", "ops", "compute_ms", "entries"}:
        raise ValueError(f"{path}: invalid snapshot fields")
    digest = hashlib.sha256(compact(snapshot)).hexdigest()
    if digest != envelope["sha256"]:
        raise ValueError(f"{path}: checksum mismatch")
    if snapshot["schema"] != SCHEMA or snapshot["curve"] != "ecdlp-96":
        raise ValueError(f"{path}: wrong engine or curve")
    try:
        target = bytes.fromhex(snapshot["target"])
    except (ValueError, TypeError) as error:
        raise ValueError(f"{path}: invalid target") from error
    if len(target) != 13 or target[0] not in (2, 3) or int.from_bytes(target[1:]) >= P:
        raise ValueError(f"{path}: invalid compressed target")
    if not isinstance(snapshot["seed"], int) or isinstance(snapshot["seed"], bool) or not 0 <= snapshot["seed"] < 2**64:
        raise ValueError(f"{path}: invalid seed")
    if not isinstance(snapshot["dp_bits"], int) or isinstance(snapshot["dp_bits"], bool) or snapshot["dp_bits"] not in range(1, 31):
        raise ValueError(f"{path}: invalid dp_bits")
    if not isinstance(snapshot["ops"], int) or isinstance(snapshot["ops"], bool) or not 0 <= snapshot["ops"] < 2**64:
        raise ValueError(f"{path}: invalid ops")
    if not isinstance(snapshot["compute_ms"], int) or isinstance(snapshot["compute_ms"], bool) or not 0 <= snapshot["compute_ms"] < 2**64:
        raise ValueError(f"{path}: invalid compute_ms")
    if not isinstance(snapshot["entries"], list):
        raise ValueError(f"{path}: invalid entries")
    return snapshot, digest


def validate_entry(entry, dp_bits):
    if set(entry) != {"x", "y", "a", "b"}:
        raise ValueError("invalid record keys")
    x, y, a, b = (integer(entry[key]) for key in ("x", "y", "a", "b"))
    if x >= P or y >= P or a >= N or b >= N or (x == 0 and y == 0):
        raise ValueError("record coordinate or scalar out of range")
    if entry["x"][0] & ((1 << dp_bits) - 1):
        raise ValueError("record does not satisfy distinguished-point mask")
    xx, yy = x * R_INV % P, y * R_INV % P
    if (yy * yy - xx * xx * xx - A * xx - B) % P:
        raise ValueError("record is off curve")
    return (x, y)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("inputs", type=Path, nargs="+")
    args = parser.parse_args()
    if len(args.inputs) < 2 or args.out in args.inputs or args.out.exists():
        parser.error("need at least two inputs and a new, distinct output path")
    snapshots = [load(path) for path in args.inputs]
    if len({digest for _, digest in snapshots}) != len(snapshots):
        raise ValueError("repeated source checkpoint")
    template = snapshots[0][0]
    dp_bits = min(s["dp_bits"] for s, _ in snapshots)
    for snapshot, _ in snapshots[1:]:
        for field in ("schema", "curve", "target", "seed"):
            if snapshot[field] != template[field]:
                raise ValueError(f"incompatible {field}")
    points = {}
    seen_by_source = []
    for path, (snapshot, digest) in zip(args.inputs, snapshots):
        seen = set()
        for i, entry in enumerate(snapshot["entries"]):
            try:
                key = validate_entry(entry, snapshot["dp_bits"])
                validate_entry(entry, dp_bits)
            except ValueError as error:
                raise ValueError(f"{path}: entry {i}: {error}") from error
            if key in seen:
                raise ValueError(f"{path}: duplicate record at {i}")
            seen.add(key)
            if key in points:
                if points[key] != entry:
                    raise ValueError(f"{path}: cross-checkpoint collision at {i}; recover scalar before merge")
                raise ValueError(f"{path}: repeated walk at {i}; source work may overlap")
            else:
                points[key] = entry
        seen_by_source.append({"path": str(path), "sha256": digest, "entries": len(seen)})
    merged = {field: template[field] for field in ("schema", "curve", "target", "seed")}
    merged.update(dp_bits=dp_bits,
                  ops=sum(s["ops"] for s, _ in snapshots),
                  compute_ms=sum(s["compute_ms"] for s, _ in snapshots),
                  entries=list(points.values()))
    if len(merged["entries"]) > 4_000_000 or merged["ops"] >= 2**64 or merged["compute_ms"] >= 2**64:
        raise ValueError("merged checkpoint exceeds native limits")
    digest = hashlib.sha256(compact(merged)).hexdigest()
    output = compact({"snapshot": merged, "sha256": digest})
    if len(output) > 1024**3:
        raise ValueError("merged checkpoint exceeds native 1 GiB limit")
    pending = args.out.with_name(args.out.name + ".pending")
    with pending.open("xb") as file:
        file.write(output)
        file.flush()
        os.fsync(file.fileno())
    pending.rename(args.out)
    print(json.dumps({"out": str(args.out), "sha256": digest, "dp_bits": dp_bits,
                      "entries": len(points), "ops": merged["ops"],
                      "compute_ms": merged["compute_ms"], "sources": seen_by_source}, indent=2))


if __name__ == "__main__":
    main()
