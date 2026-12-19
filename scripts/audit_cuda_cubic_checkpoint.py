"""Independently sample-check a BN-96 CUDA orbit checkpoint.

This verifies the checkpoint checksum, subgroup, canonical orbit position,
distinguished-point rule, and coefficient relation using Python integers.
It never modifies the checkpoint and does not constitute a solved proof.
"""

import argparse
import hashlib
import json
import random
from pathlib import Path

from audit_cuda_negation_checkpoint import add, integer, mul, target_point
from audit_ecdsa import CURVES, require


CUBIC_SCHEMA = "ecdlp-participant/cuda-mont96-bn96-cubic-orbit/v4"
ENDPOINT_SCHEMA = "ecdlp-participant/cuda-mont96-bn96-endpoint-orbit/v1"


def cubic_root(modulus):
    exponent = (modulus - 1) // 3
    for base in range(2, 256):
        root = pow(base, exponent, modulus)
        if root != 1 and pow(root, 3, modulus) == 1:
            return root
    raise ValueError("missing nontrivial cubic root")


def audit(path, samples, endpoint_orbit=False):
    raw = path.read_bytes()
    require(len(raw) <= 1024**3, "checkpoint exceeds 1 GiB")
    envelope = json.loads(raw)
    require(set(envelope) == {"snapshot", "sha256"}, "invalid checkpoint envelope")
    snapshot = envelope["snapshot"]
    compact = json.dumps(snapshot, separators=(",", ":"), ensure_ascii=False).encode()
    require(hashlib.sha256(compact).hexdigest() == envelope["sha256"], "checkpoint checksum mismatch")
    schema = ENDPOINT_SCHEMA if endpoint_orbit else CUBIC_SCHEMA
    require(snapshot["schema"] == schema and snapshot["curve"] == "bn-96", "wrong checkpoint engine")

    p, a, b, n, gx, gy, width = CURVES["bn-96"]
    generator = gx, gy
    target = target_point(snapshot["target"], p, a, b, width)
    require(mul(n, generator, p, a) is None, "generator outside subgroup")
    require(mul(n, target, p, a) is None, "target outside subgroup")
    beta = cubic_root(p)
    eigenvalue = cubic_root(n)
    expected_image = beta * gx % p, gy
    require(any(mul(lam, generator, p, a) == expected_image for lam in
                (eigenvalue, eigenvalue * eigenvalue % n)), "cubic map mismatch")

    bits = snapshot["dp_bits"]
    require(type(bits) is int and 1 <= bits <= 30, "invalid distinguished-point bits")
    entries = snapshot["entries"]
    require(isinstance(entries, list) and entries, "empty or invalid checkpoint entries")
    rng = random.Random(0xEC96)
    indices = (range(len(entries)) if samples >= len(entries) else
               sorted({0, len(entries) - 1} | {rng.randrange(len(entries)) for _ in range(samples)}))
    montgomery = 2**96
    inverse_r = pow(montgomery, -1, p)
    for index in indices:
        entry = entries[index]
        require(set(entry) == {"x", "y", "a", "b"}, f"invalid record keys at {index}")
        x, y, alpha, gamma = (integer(entry[key]) for key in ("x", "y", "a", "b"))
        require(x < p and y < p and alpha < n and gamma < n, f"record out of range at {index}")
        distinguished = y if endpoint_orbit else x
        require(distinguished & ((1 << bits) - 1) == 0,
                f"record not distinguished at {index}")
        require(y <= -y % p, f"record not sign-canonical at {index}")
        plain_x = x * inverse_r % p
        orbit_x = (x, (plain_x * beta % p) * montgomery % p,
                   (plain_x * beta * beta % p) * montgomery % p)
        require(x == min(orbit_x), f"record not cubic-canonical at {index}")
        observed = plain_x, y * inverse_r % p
        expected = add(mul(alpha, generator, p, a), mul(gamma, target, p, a), p, a)
        require(observed == expected, f"coefficient relation mismatch at {index}")
    return {"file": str(path), "sha256": hashlib.sha256(raw).hexdigest(),
            "curve": "bn-96", "mode": "endpoint-orbit" if endpoint_orbit else "cubic-orbit",
            "entries": len(entries), "sampled": len(indices),
            "coefficients": "valid"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("--samples", type=int, default=32)
    parser.add_argument("--endpoint-orbit", action="store_true",
                        help="audit an endpoint-orbit checkpoint instead of the cubic-walk mode")
    args = parser.parse_args()
    require(1 <= args.samples <= 10000, "--samples must be 1..10000")
    print(json.dumps(audit(args.checkpoint, args.samples, args.endpoint_orbit), sort_keys=True))


if __name__ == "__main__":
    main()
