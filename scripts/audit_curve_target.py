"""Independent SS curve result check, including full-denominator Tate pairings.

Uses ordinary Python integers and affine curve arithmetic. No search or native
precomputation is trusted, and no participant proof or beacon is involved.
"""
import json
from pathlib import Path
import sys
from audit_polynomial import CURVES, hex_value, require
from audit_relations import ordered
from audit_field_target import audit as audit_field

# Published generators, from ecdlp-core revision d87a6bfe.
GENERATORS = {
    'ss-36': (5, 0x12ef4e02f8),
    'ss-52': (6, 0x12bd3ad70c8a42),
    'ss-128': (11, 0x144770100b24a018c5569eb310504222),
    'ss-192': (10, 0x1166767a3f18f3918c41770a3011b094e97ad0fbd9bb6bae),
    'ss-256': (5, 0x64929ddd8aad8db897b103b93d1ce2142f4d012a7dbafa78d193b0728d79df3e),
}


def add(a, b, p):
    if a is None:
        return b
    if b is None:
        return a
    x, y = a
    u, v = b
    if x == u and (y+v) % p == 0:
        return None
    slope = ((3*x*x+1)*pow(2*y, -1, p) if x == u else
             (v-y)*pow(u-x, -1, p)) % p
    xx = (slope*slope-x-u) % p
    return xx, (slope*(x-xx)-y) % p


def multiply(k, a, p):
    r = None
    while k:
        if k & 1:
            r = add(r, a, p)
        a = add(a, a, p)
        k >>= 1
    return r


def field_multiply(a, b, p):
    return ((a[0]*b[0]-a[1]*b[1]) % p,
            (a[0]*b[1]+a[1]*b[0]) % p)


def field_power(a, n, p):
    r = (1, 0)
    while n:
        if n & 1:
            r = field_multiply(r, a, p)
        a = field_multiply(a, a, p)
        n >>= 1
    return r


def pairing(q, curve):
    """Reduced Tate(q, distortion(G)), retaining every vertical denominator."""
    p, ell = CURVES[curve]
    gx, gy = GENERATORS[curve]
    evaluation_x = -gx % p
    def step(a, b):
        if a is None or b is None:
            return add(a, b, p), (1, 0)
        x, y = a
        u, v = b
        if x == u and (y+v) % p == 0:
            return None, ((evaluation_x-x) % p, 0)
        slope = ((3*x*x+1)*pow(2*y, -1, p) if x == u else
                 (v-y)*pow(u-x, -1, p)) % p
        new = add(a, b, p)
        line = ((-y-slope*(evaluation_x-x)) % p, gy)
        denominator = (evaluation_x-new[0]) % p
        inverse = pow(denominator, -1, p)
        return new, (line[0]*inverse % p, line[1]*inverse % p)
    current = q
    value = (1, 0)
    for bit in bin(ell)[3:]:
        current, factor = step(current, current)
        value = field_multiply(field_multiply(value, value, p), factor, p)
        if bit == '1':
            current, factor = step(current, q)
            value = field_multiply(value, factor, p)
    require(current is None, 'Miller input not in the ell-torsion')
    result = field_power(value, (p*p-1)//ell, p)
    require(result != (1, 0) and field_power(result, ell, p) == (1, 0),
            'degenerate pairing')
    return result


def audit(proof):
    ordered(proof, ('schema', 'polynomial', 'target', 'generator_log', 'target_log', 'scalar'))
    require(proof['schema'] == 'ecdlp-participant/sieve-curve-logarithm/v1',
            'unsupported curve-logarithm schema')
    polynomial = proof['polynomial']
    curve = polynomial['curve']
    require(curve in GENERATORS, 'unsupported SS curve')
    p, ell = CURVES[curve]
    require(isinstance(proof['target'], list) and len(proof['target']) == 2,
            'wrong curve target dimensions')
    q = tuple(hex_value(v, p) for v in proof['target'])
    require((q[1]*q[1]-q[0]**3-q[0]) % p == 0, 'target off curve')
    require(multiply(ell, q, p) is None, 'target outside prime subgroup')
    g = GENERATORS[curve]
    require((g[1]*g[1]-g[0]**3-g[0]) % p == 0 and multiply(ell, g, p) is None,
            'invalid published generator')
    base_log = hex_value(proof['generator_log'], ell)
    target_log = hex_value(proof['target_log'], ell)
    scalar = hex_value(proof['scalar'], ell)
    require(base_log != 0 and scalar != 0, 'zero generator log or curve scalar')
    for point, value in ((g, base_log), (q, target_log)):
        image = pairing(point, curve)
        audit_field(dict(schema='ecdlp-participant/sieve-field-logarithm/v1',
                         polynomial=polynomial, element=[format(v, 'x') for v in image],
                         logarithm=format(value, 'x')))
    require(scalar == target_log*pow(base_log, -1, ell) % ell, 'incorrect field-log ratio')
    require(multiply(scalar, g, p) == q, 'incorrect original-curve scalar')
    return dict(valid=True, curve=curve, scalar=proof['scalar'], complete_nfs=False)


if __name__ == '__main__':
    try:
        with Path(sys.argv[1]).open('rb') as stream:
            raw = stream.read(65537)
        require(len(raw) <= 65536, 'curve-log proof exceeds 64 KiB')
        print(json.dumps(audit(json.loads(raw)), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f'Invalid curve logarithm: {error}')
