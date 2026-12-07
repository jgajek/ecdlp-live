"""Regenerate independent affine/RFC6979 vectors for the four added curves.

Uses only Python integers and the standard library. These known scalar vectors
are arithmetic/signing checks, not solved daily challenge keys or submissions.
"""
import argparse
import hashlib
import hmac
import json
from pathlib import Path
from audit_ecdsa import CURVES, audit, require

NAMES = ('eccp-109', 'ss-192', 'ss-256', 'mnt4-126')


def vectors():
    result = []
    for name in NAMES:
        p, a, b, n, gx, gy, width = CURVES[name]
        require((4*a*a*a+27*b*b) % p != 0, 'singular published curve')
        if name.startswith('ss-'):
            require(p % 4 == 3 and p+1 == 4*n and pow(p, 2, n) == 1 and p % n != 1,
                    'invalid supersingular order or embedding degree')
        elif name == 'mnt4-126':
            require(pow(p, 4, n) == 1 and pow(p, 2, n) != 1 and (p+1-n)**2 <= 4*p,
                    'invalid MNT4 embedding degree or Hasse bound')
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
        z = int.from_bytes(digest, 'big') >> max(0, 256-bits)
        seed = d.to_bytes(size, 'big') + (z % n).to_bytes(size, 'big')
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
        signature = r.to_bytes(width, 'big')+s.to_bytes(width, 'big')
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
    print('Independent subgroup, compressed-key and RFC6979/ECDSA checks passed for four curves.')
