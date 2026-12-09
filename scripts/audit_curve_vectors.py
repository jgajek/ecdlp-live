"""Regenerate independent affine/RFC6979 vectors for selected Weierstrass curves.

Uses only Python integers and the standard library. These known scalar vectors
are arithmetic/signing checks, not solved daily challenge keys or submissions.
"""
import argparse
import hashlib
import hmac
import json
from pathlib import Path
from audit_ecdsa import CURVES, audit, require

NAMES = ('eccp-109', 'ss-192', 'ss-256', 'mnt4-126', 'curve125', 'eccp-131',
         'secp144k1', 'brainpoolp256r1', 'p521', 'ss-320', 'ss-384', 'cp3-240', 'mnt6-159', 'ss-128', 'bn-96')


def vectors():
    result = []
    for name in NAMES:
        p, a, b, n, gx, gy, width = CURVES[name]
        scalar_width = 15 if name == 'cp3-240' else width
        require((4*a*a*a+27*b*b) % p != 0, 'singular published curve')
        if name.startswith('ss-'):
            require(p % 4 == 3 and p+1 == 4*n and pow(p, 2, n) == 1 and p % n != 1,
                    'invalid supersingular order or embedding degree')
        elif name == 'bn-96':
            u = 0x57e4b3
            require(p == 36*u**4+36*u**3+24*u**2+6*u+1 and
                    n == 36*u**4+36*u**3+18*u**2+6*u+1 and
                    a == 0 and b == 3 and (gx, gy) == (1, 2), 'invalid BN parameters')
            require(pow(p, 12, n) == 1 and all(pow(p, d, n) != 1 for d in (1, 2, 3, 4, 6)),
                    'invalid BN12 embedding degree')
            require((p+1-n)**2 <= 4*p, 'invalid BN Hasse bound')
        elif name == 'mnt4-126':
            require(pow(p, 4, n) == 1 and pow(p, 2, n) != 1 and (p+1-n)**2 <= 4*p,
                    'invalid MNT4 embedding degree or Hasse bound')
        elif name in ('curve125', 'cp3-240', 'mnt6-159'):
            cofactor = {'curve125': 4, 'cp3-240': 0x03ef543e4f5d9f4197dd10d3e3d2c218,
                        'mnt6-159': 3}[name]
            require((p+1-cofactor*n)**2 <= 4*p, 'invalid cofactored Hasse bound')
            if name == 'cp3-240':
                require(pow(p, 3, n) == 1 and p % n != 1, 'invalid CP3 embedding degree')
            if name == 'mnt6-159':
                require(pow(p, 6, n) == 1 and pow(p, 3, n) != 1 and pow(p, 2, n) != 1,
                        'invalid MNT6 embedding degree')
        else:
            require((p+1-n)**2 <= 4*p, 'invalid prime-order Hasse bound')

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
            value = None
            while k:
                if k & 1:
                    value = add(value, point)
                point = add(point, point)
                k >>= 1
            return value

        g = gx, gy
        require((gy*gy-gx**3-a*gx-b) % p == 0 and mul(n, g) is None,
                'invalid published generator or subgroup')
        d = 17
        q = mul(d, g)
        message = f'ecdlp.live|v1|{name}|34570612|curve_test'
        digest = hashlib.sha256(message.encode()).digest()
        bits = n.bit_length()
        size = (bits+7)//8
        nonce_hash = int.from_bytes(digest, 'big') >> max(0, 256-bits)
        message_digest = hashlib.sha512(message.encode()).digest() if name == 'p521' else digest
        z = int.from_bytes(message_digest, 'big') >> max(0, len(message_digest)*8-bits)
        seed = d.to_bytes(size, 'big') + (nonce_hash % n).to_bytes(size, 'big')
        key, value = bytes(32), bytes([1])*32

        def mac(k, v):
            return hmac.digest(k, v, 'sha256')

        key = mac(key, value+b'\x00'+seed)
        value = mac(key, value)
        key = mac(key, value+b'\x01'+seed)
        value = mac(key, value)
        while True:
            raw = b''
            while len(raw) < size:
                value = mac(key, value)
                raw += value
            k = int.from_bytes(raw, 'big') >> (len(raw)*8-bits)
            if 1 <= k < n:
                r = mul(k, g)[0] % n
                s = pow(k, -1, n)*(z+r*d) % n
                if r and s:
                    break
            key = mac(key, value+b'\x00')
            value = mac(key, value)
        s = min(s, n-s)
        compressed = bytes([2+(q[1] & 1)])+q[0].to_bytes(width, 'big')
        signature = r.to_bytes(scalar_width, 'big')+s.to_bytes(scalar_width, 'big')
        proof = dict(curve_id=name, public_key_compressed=compressed.hex(),
                     signature_hex=signature.hex(), message=message,
                     beacon=dict(round=34570612), handle='curve_test')
        audit(proof)
        result.append(dict(curve=name, scalar=format(d, 'x'),
                           public_key_compressed=compressed.hex(),
                           message=message, signature_hex=signature.hex()))
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('fixture', type=Path)
    parser.add_argument('--write', action='store_true', help='create a new fixture; refuses overwrite')
    args = parser.parse_args()
    expected = vectors()
    if args.write:
        with args.fixture.open('x', encoding='utf-8', newline='\n') as stream:
            json.dump(expected, stream, indent=2)
            stream.write('\n')
    else:
        require(json.loads(args.fixture.read_text(encoding='utf-8')) == expected,
                'curve vector mismatch')
    print(f'Independent subgroup, compressed-key and RFC6979/ECDSA checks passed for {len(expected)} curves.')
