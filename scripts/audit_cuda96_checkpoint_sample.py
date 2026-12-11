"""Independently sample-check checkpoint walk coefficients against A*G+B*Q."""

import json
import random
import sys
from pathlib import Path

from merge_cuda96_checkpoints import A, B, N, P, R_INV, integer, load

GX, GY = 2, 0x6EAAD194BD901851B2F6CFAA


def add(left, right):
    if left is None:
        return right
    if right is None:
        return left
    x, y = left
    u, v = right
    if x == u:
        if (y + v) % P == 0:
            return None
        slope = (3 * x * x + A) * pow(2 * y, -1, P) % P
    else:
        slope = (v - y) * pow(u - x, -1, P) % P
    xx = (slope * slope - x - u) % P
    return xx, (slope * (x - xx) - y) % P


def mul(k, point):
    result = None
    while k:
        if k & 1:
            result = add(result, point)
        point = add(point, point)
        k >>= 1
    return result


def point(raw):
    value = bytes.fromhex(raw)
    if len(value) != 13 or value[0] not in (2, 3):
        raise ValueError("invalid compressed point")
    x = int.from_bytes(value[1:])
    yy = (x * x * x + A * x + B) % P
    y = pow(yy, (P + 1) // 4, P)
    if y * y % P != yy:
        raise ValueError("point off curve")
    if y % 2 != value[0] % 2:
        y = -y % P
    return x, y


def main():
    for filename in sys.argv[1:]:
        snapshot, digest = load(Path(filename))
        q = point(snapshot["target"])
        if mul(N, q) is not None or mul(N, (GX, GY)) is not None:
            raise ValueError(f"{filename}: target or generator outside subgroup")
        rng = random.Random(0xEC96)
        entries = snapshot["entries"]
        indices = sorted(set([0, len(entries) - 1] +
                             [rng.randrange(len(entries)) for _ in range(14)]))
        for i in indices:
            entry = entries[i]
            a, b = integer(entry["a"]), integer(entry["b"])
            expected = add(mul(a, (GX, GY)), mul(b, q))
            observed = (integer(entry["x"]) * R_INV % P,
                        integer(entry["y"]) * R_INV % P)
            if expected != observed:
                raise ValueError(f"{filename}: coefficient mismatch at entry {i}")
        print(json.dumps({"file": filename, "sha256": digest,
                          "entries": len(entries), "sampled": len(indices),
                          "coefficients": "valid"}))


if __name__ == "__main__":
    main()
