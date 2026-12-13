"""Independently sample-check CUDA negation-orbit checkpoint relations.

The checkpoint is never modified. This is an arithmetic audit, not a solver or
a substitute for a complete signed proof.
"""

import argparse
import hashlib
import json
import random
from pathlib import Path

from audit_ecdsa import CURVES, require


SCHEMA = "ecdlp-participant/cuda-mont96-negation-orbit/v1"


def integer(limbs):
    require(
        isinstance(limbs, list)
        and len(limbs) == 3
        and all(type(word) is int and 0 <= word < 2**32 for word in limbs),
        "invalid 96-bit limbs",
    )
    return sum(word << (32 * i) for i, word in enumerate(limbs))


def add(left, right, p, a):
    if left is None:
        return right
    if right is None:
        return left
    x, y = left
    u, v = right
    if x == u:
        if (y + v) % p == 0:
            return None
        slope = (3 * x * x + a) * pow(2 * y, -1, p) % p
    else:
        slope = (v - y) * pow(u - x, -1, p) % p
    xx = (slope * slope - x - u) % p
    return xx, (slope * (x - xx) - y) % p


def mul(k, point, p, a):
    result = None
    while k:
        if k & 1:
            result = add(result, point, p, a)
        point = add(point, point, p, a)
        k >>= 1
    return result


def target_point(encoded, p, a, b, width):
    raw = bytes.fromhex(encoded)
    require(len(raw) == width + 1 and raw[0] in (2, 3), "invalid compressed target")
    x = int.from_bytes(raw[1:])
    require(x < p, "target x outside field")
    y = pow((x**3 + a * x + b) % p, (p + 1) // 4, p)
    require((y * y - x**3 - a * x - b) % p == 0, "target is off curve")
    if y % 2 != raw[0] % 2:
        y = -y % p
    return x, y


def audit(path, samples):
    raw = path.read_bytes()
    require(len(raw) <= 1024**3, "checkpoint exceeds 1 GiB")
    envelope = json.loads(raw)
    require(set(envelope) == {"snapshot", "sha256"}, "invalid checkpoint envelope")
    snapshot = envelope["snapshot"]
    compact = json.dumps(snapshot, separators=(",", ":"), ensure_ascii=False).encode()
    require(hashlib.sha256(compact).hexdigest() == envelope["sha256"], "checkpoint checksum mismatch")
    require(snapshot["schema"] == SCHEMA, "wrong checkpoint engine")
    curve = snapshot["curve"]
    require(curve in ("ecdlp-80", "ecdlp-96"), "unsupported checkpoint curve")
    p, a, b, n, gx, gy, width = CURVES[curve]
    generator = gx, gy
    target = target_point(snapshot["target"], p, a, b, width)
    require(mul(n, generator, p, a) is None, "generator outside subgroup")
    require(mul(n, target, p, a) is None, "target outside subgroup")
    bits = snapshot["dp_bits"]
    require(type(bits) is int and 1 <= bits <= 30, "invalid distinguished-point bits")
    entries = snapshot["entries"]
    require(isinstance(entries, list) and entries, "empty or invalid checkpoint entries")
    rng = random.Random(0xEC80)
    indices = sorted({0, len(entries) - 1} | {rng.randrange(len(entries)) for _ in range(samples)})
    inverse_r = pow(2**96, -1, p)
    for index in indices:
        entry = entries[index]
        require(set(entry) == {"x", "y", "a", "b"}, f"invalid record keys at {index}")
        x, y, alpha, beta = (integer(entry[key]) for key in ("x", "y", "a", "b"))
        require(x < p and y < p and alpha < n and beta < n, f"record out of range at {index}")
        require(x & ((1 << bits) - 1) == 0, f"record not distinguished at {index}")
        require(y <= -y % p, f"record not canonical at {index}")
        observed = x * inverse_r % p, y * inverse_r % p
        expected = add(mul(alpha, generator, p, a), mul(beta, target, p, a), p, a)
        require(observed == expected, f"coefficient relation mismatch at {index}")
    return {
        "file": str(path),
        "sha256": hashlib.sha256(raw).hexdigest(),
        "curve": curve,
        "entries": len(entries),
        "sampled": len(indices),
        "coefficients": "valid",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("--samples", type=int, default=32)
    args = parser.parse_args()
    require(1 <= args.samples <= 10000, "--samples must be 1..10000")
    print(json.dumps(audit(args.checkpoint, args.samples), sort_keys=True))


if __name__ == "__main__":
    main()
