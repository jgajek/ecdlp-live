"""Independent Python integer-arithmetic check of participant ECDSA proofs.

Checks curve/subgroup membership, P1363 low-s encoding and the canonical message.
This diagnostic does NOT verify BLS or rederive Q with hash-to-curve; run the
Rust `verify` command as well. No dependencies beyond Python 3.10+.
"""
import hashlib
import json
import re
import sys
from pathlib import Path

# p, a, b, n, Gx, Gy, coordinate bytes, from the published curve parameters.
CURVES = {
    "eccp-109": (0x1bd579792b380b5b521e6d9fb599, 0x0fd4c926fd178e9805e663021744, 0x153d3cbb508ffe3a7f31ff4faffd, 0x1bd579792b380b049c4d13a75ae5, 0x04cc974ebbcbfdc3636feb9f11c7, 0x07611b0eb1229c0bfc5f35521692, 14),
    "ss-192": (0xa51058bcd34160fc58257cbb0a1d6caa51175124e9fb106b, 1, 0, 0x2944162f34d0583f16095f2ec2875b2a9445d4493a7ec41b, 10, 0x1166767a3f18f3918c41770a3011b094e97ad0fbd9bb6bae, 24),
    "ss-256": (0xaf3284467eae6496fafdf4d5083dd823803c95d4be09905c5002cfd9e54d458b, 1, 0, 0x2bcca1119fab9925bebf7d35420f7608e00f25752f8264171400b3f679535163, 5, 0x64929ddd8aad8db897b103b93d1ce2142f4d012a7dbafa78d193b0728d79df3e, 32),
    "mnt4-126": (0x33596ba8606bb014d1f9f66e65d97751, 0x33596ba8606bb014d1f9f66e65d9774e, 0x229a572ee5271aecdb2b04ac17a13bb9, 0x33596ba8606bb01544a140ea0926d901, 4, 0x19e86a464e2088c96dec50506c955514, 16),
    "ecdlp-36": (2**36-5, 2**36-8, 33, 0xffff911cb, 2, 0x3f3f2025c, 5),
    "ecdlp-52": (2**52-173, 2**52-176, 124, 0xffffff93b7551, 2, 0xbaa6a51ea47ae, 7),
    "ecdlp-64": (2**64-189, 2**64-192, 147, 0xfffffffff4110c1d, 4, 0xc8ff979844ad4580, 8),
    "ecdlp-80": (2**80-65, 2**80-68, 5, 0xfffffffffe820ef79bab, 7, 0x1112b53010172edf2664, 10),
    "ecdlp-96": (2**96-17, 2**96-20, 73, 0xffffffffffffc9e15e67db59, 2, 0x6eaad194bd901851b2f6cfaa, 12),
    "ss-36": (2**38-3213, 1, 0, 0xffffffcdd, 5, 0x12ef4e02f8, 5),
    "ss-52": (2**54-1341, 1, 0, 0x000f_ffff_ffff_feb1, 6, 0x12bd3ad70c8a42, 7),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def modular_sqrt(a, p):
    a %= p
    if a == 0:
        return 0
    require(pow(a, (p-1)//2, p) == 1, "nonsquare point ordinate")
    if p % 4 == 3:
        return pow(a, (p+1)//4, p)
    q, m = p-1, 0
    while q % 2 == 0:
        q //= 2
        m += 1
    z = 2
    while pow(z, (p-1)//2, p) != p-1:
        z += 1
    c, t, r = pow(z, q, p), pow(a, q, p), pow(a, (q+1)//2, p)
    while t != 1:
        i, v = 0, t
        while v != 1 and i < m:
            v = v*v % p
            i += 1
        require(i < m, "invalid Tonelli-Shanks state")
        b = pow(c, 1 << (m-i-1), p)
        r, c, t, m = r*b % p, b*b % p, t*b*b % p, i
    require(r*r % p == a, "invalid square root")
    return r


def audit(proof):
    p, a, b, n, gx, gy, width = CURVES[proof["curve_id"]]

    def on_curve(point):
        return point is None or (0 <= point[0] < p and 0 <= point[1] < p and
                                 (point[1]**2-point[0]**3-a*point[0]-b) % p == 0)

    def add(left, right):
        if left is None:
            return right
        if right is None:
            return left
        x, y = left
        u, v = right
        if x == u:
            if (y+v) % p == 0:
                return None
            slope = (3*x*x+a)*pow(2*y, -1, p) % p
        else:
            slope = (v-y)*pow(u-x, -1, p) % p
        xx = (slope*slope-x-u) % p
        return xx, (slope*(x-xx)-y) % p

    def mul(k, point):
        result = None
        while k:
            if k & 1:
                result = add(result, point)
            point = add(point, point)
            k >>= 1
        return result

    raw = bytes.fromhex(proof["public_key_compressed"])
    require(len(raw) == width+1 and raw[0] in (2, 3), "invalid compressed key")
    x = int.from_bytes(raw[1:])
    require(x < p, "x out of range")
    y = modular_sqrt((x*x*x+a*x+b) % p, p)
    if y % 2 != raw[0] % 2:
        y = (-y) % p
    q, g = (x, y), (gx, gy)
    require(on_curve(q) and on_curve(g), "point off curve")
    require(mul(n, q) is None and mul(n, g) is None, "point outside subgroup")
    require(re.fullmatch(r"[A-Za-z0-9_]{1,15}", proof["handle"]), "invalid handle")
    message = f"ecdlp.live|v1|{proof['curve_id']}|{proof['beacon']['round']}|{proof['handle']}"
    require(message == proof["message"], "message mismatch")
    sig = bytes.fromhex(proof["signature_hex"])
    require(len(sig) == 2*width, "invalid P1363 width")
    r, s = int.from_bytes(sig[:width]), int.from_bytes(sig[width:])
    require(1 <= r < n and 1 <= s <= n//2, "invalid r or noncanonical s")
    z = int.from_bytes(hashlib.sha256(message.encode()).digest()) >> (256-n.bit_length())
    inv_s = pow(s, -1, n)
    point = add(mul(z*inv_s % n, g), mul(r*inv_s % n, q))
    require(point is not None and point[0] % n == r, "invalid ECDSA signature")


if __name__ == "__main__":
    try:
        require(len(sys.argv) > 1, "usage: python scripts/audit_ecdsa.py PROOF.json [...]")
        for name in sys.argv[1:]:
            audit(json.loads(Path(name).read_text(encoding="utf-8")))
            print(f"Independent ECDSA check passed: {name}")
    except (ValueError, KeyError, OSError) as error:
        sys.exit(f"Audit failed: {error}")
