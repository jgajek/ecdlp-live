"""Independent full-denominator MNT4-126 reduced Tate certificate replay.

Flat polynomial arithmetic and Euclidean inverses are independent of the native
Montgomery/Karatsuba tower. This verifies a reduction, not a recovered daily key.
"""
import json
import sys
from pathlib import Path
from audit_ecdsa import CURVES, require
from audit_polynomial import hex_value


class Field:
    def __init__(self, p, nu):
        require(p % 4 == 1 and 0 < nu < p and pow(nu, (p-1)//2, p) == p-1,
                'reducible MNT4 binomial tower')
        self.p, self.nu = p, nu
        self.zero, self.one = (0, 0, 0, 0), (1, 0, 0, 0)

    def integer(self, n): return n % self.p, 0, 0, 0
    def add(self, a, b): return tuple((x+y) % self.p for x, y in zip(a, b))
    def sub(self, a, b): return tuple((x-y) % self.p for x, y in zip(a, b))
    def neg(self, a): return self.sub(self.zero, a)

    def mul(self, a, b):
        out = [0]*7
        for i, x in enumerate(a):
            for j, y in enumerate(b): out[i+j] += x*y
        for i in range(6, 3, -1): out[i-4] += self.nu*out[i]
        return tuple(x % self.p for x in out[:4])

    def power(self, a, n):
        out = self.one
        while n:
            if n & 1: out = self.mul(out, a)
            a = self.mul(a, a)
            n >>= 1
        return out

    def inverse(self, a):
        # Extended Euclid in Fp[X], rather than the native tower norm formula.
        p = self.p
        def trim(x):
            while x and not x[-1]: x.pop()
            return x
        def div(a, b):
            a = a[:]
            quotient = [0]*max(0, len(a)-len(b)+1)
            inv = pow(b[-1], -1, p)
            while len(a) >= len(b):
                offset, factor = len(a)-len(b), a[-1]*inv % p
                quotient[offset] = factor
                for i, c in enumerate(b): a[offset+i] = (a[offset+i]-factor*c) % p
                trim(a)
            return trim(quotient), a
        def sub(a, b):
            return trim([((a[i] if i < len(a) else 0)-(b[i] if i < len(b) else 0)) % p
                         for i in range(max(len(a), len(b)))])
        def mul(a, b):
            if not a or not b: return []
            out = [0]*(len(a)+len(b)-1)
            for i, x in enumerate(a):
                for j, y in enumerate(b): out[i+j] = (out[i+j]+x*y) % p
            return trim(out)
        r, s = [(-self.nu) % p, 0, 0, 0, 1], trim(list(a))
        u, v = [], [1]
        while s:
            q, remainder = div(r, s)
            r, s, u, v = s, remainder, v, sub(u, mul(q, v))
        require(len(r) == 1, 'noninvertible MNT4 field element')
        inv = pow(r[0], -1, p)
        _, out = div([(x*inv) % p for x in u], [(-self.nu) % p, 0, 0, 0, 1])
        out = tuple(out+[0]*(4-len(out)))
        require(self.mul(a, out) == self.one, 'MNT4 inverse residual')
        return out


def add(q, r, field, a):
    if q is None: return r
    if r is None: return q
    x, y = q
    u, v = r
    if x == u and field.add(y, v) == field.zero: return None
    numerator, denominator = ((field.add(field.mul(field.integer(3), field.mul(x, x)), field.integer(a)),
                               field.add(y, y)) if x == u else (field.sub(v, y), field.sub(u, x)))
    slope = field.mul(numerator, field.inverse(denominator))
    xx = field.sub(field.sub(field.mul(slope, slope), x), u)
    return xx, field.sub(field.mul(slope, field.sub(x, xx)), y)


def scale(k, q, field, a):
    out = None
    while k:
        if k & 1: out = add(out, q, field, a)
        q = add(q, q, field, a)
        k >>= 1
    return out


def pairing(q, evaluation, field, a, n):
    p = field.p
    ex, ey = evaluation
    def step(q, r):
        if q is None: return r, field.one
        if r is None: return q, field.one
        x, y = q
        u, v = r
        if x == u and (y+v) % p == 0: return None, field.sub(ex, field.integer(x))
        slope = ((3*x*x+a)*pow(2*y, -1, p) if x == u else (v-y)*pow(u-x, -1, p)) % p
        xx = (slope*slope-x-u) % p
        yy = (slope*(x-xx)-y) % p
        line = field.sub(field.sub(ey, field.integer(y)),
                         field.mul(field.integer(slope), field.sub(ex, field.integer(x))))
        divisor = field.sub(ex, field.integer(xx))
        return (xx, yy), field.mul(line, field.inverse(divisor))
    current, value = q, field.one
    for bit in bin(n)[3:]:
        current, line = step(current, current)
        value = field.mul(field.mul(value, value), line)
        if bit == '1':
            current, line = step(current, q)
            value = field.mul(value, line)
    require(current is None and value != field.zero, 'MNT4 Miller torsion or pole')
    out = field.power(value, (p**4-1)//n)
    require(out != field.one and field.power(out, n) == field.one, 'degenerate MNT4 pairing')
    return out


def full_miller(k, q, evaluation, field, a):
    """Affine full-denominator Miller function; signed k, arbitrary field points."""
    require(k != 0, 'zero Miller loop')
    def step(q, r):
        if q is None: return r, field.one
        if r is None: return q, field.one
        x, y = q
        u, v = r
        ex, ey = evaluation
        if x == u and field.add(y, v) == field.zero:
            return None, field.sub(ex, x)
        num, den = ((field.add(field.mul(field.integer(3), field.mul(x, x)), field.integer(a)),
                     field.add(y, y)) if x == u else (field.sub(v, y), field.sub(u, x)))
        slope = field.mul(num, field.inverse(den))
        result = add(q, r, field, a)
        line = field.sub(field.sub(ey, y), field.mul(slope, field.sub(ex, x)))
        return result, field.mul(line, field.inverse(field.sub(ex, result[0])))
    current, value = q, field.one
    for bit in bin(abs(k))[3:]:
        current, line = step(current, current)
        value = field.mul(field.mul(value, value), line)
        if bit == '1':
            current, line = step(current, q)
            value = field.mul(value, line)
    if k < 0:
        vertical = field.one if current is None else field.sub(evaluation[0], current[0])
        value = field.inverse(field.mul(value, vertical))
        current = None if current is None else (current[0], field.neg(current[1]))
    return current, value


def audit(proof):
    keys = {'schema', 'curve', 'characteristic', 'subgroup_order', 'embedding_degree',
            'nonresidue', 'extension_curve_order', 'g2', 'target', 'generator_image', 'target_image'}
    require(isinstance(proof, dict), 'MNT4 certificate object')
    if 'pairing' in proof: keys.add('pairing')
    require(set(proof) == keys, 'MNT4 certificate fields')
    algorithm = proof.get('pairing')
    require(((proof['schema'] == 'ecdlp-participant/mnt4-pairing/v1' and algorithm is None) or
             (proof['schema'] == 'ecdlp-participant/mnt4-pairing/v2' and algorithm == 'ate'))
            and proof['curve'] == 'mnt4-126'
            and type(proof['embedding_degree']) is int and proof['embedding_degree'] == 4, 'MNT4 schema or curve')
    p, a, b, n, gx, gy, _ = CURVES['mnt4-126']
    require(proof['characteristic'] == format(p, 'x') and proof['subgroup_order'] == format(n, 'x'), 'MNT4 published parameters')
    require(pow(p, 4, n) == 1 and pow(p, 2, n) != 1, 'wrong MNT4 embedding degree')
    trace = p+1-n
    require(trace*trace <= 4*p and n*n > 16*p, 'MNT4 Hasse uniqueness')
    previous, current = 2, trace
    for _ in range(2, 5): previous, current = current, trace*current-p*previous
    order = p**4+1-current
    require(proof['extension_curve_order'] == format(order, 'x') and order % (n*n) == 0
            and order % (n*n*n) != 0, 'wrong extension curve order')
    field = Field(p, hex_value(proof['nonresidue'], p))
    def element(value):
        require(isinstance(value, list) and len(value) == 4, 'MNT4 element dimensions')
        return tuple(hex_value(x, p) for x in value)
    def on_curve(point):
        x, y = point
        return field.mul(y, y) == field.add(field.add(field.mul(field.mul(x, x), x),
                      field.mul(field.integer(a), x)), field.integer(b))
    require(isinstance(proof['g2'], list) and len(proof['g2']) == 2, 'MNT4 G2 dimensions')
    g2 = tuple(element(v) for v in proof['g2'])
    require(on_curve(g2) and scale(n, g2, field, a) is None, 'MNT4 G2 curve or torsion')
    frobenius = tuple(field.power(v, p) for v in g2)
    require(frobenius == scale(p, g2, field, a), 'MNT4 G2 Frobenius eigenvalue')
    require(isinstance(proof['target'], list) and len(proof['target']) == 2, 'MNT4 target dimensions')
    target = tuple(hex_value(v, p) for v in proof['target'])
    for point, image in [((gx, gy), proof['generator_image']), (target, proof['target_image'])]:
        embedded = tuple(field.integer(v) for v in point)
        require(on_curve(embedded) and scale(n, embedded, field, a) is None, 'MNT4 G1 curve or torsion')
        if algorithm == 'ate':
            # For this MNT family r=T²+1 and p=T²+T+1, T=t-1=p-r.
            # The ate/Tate identity A^c=t_r(Q,P)^L has c=4T³, L=r-2,
            # hence t_r(Q,P)=A^(2T). Replay the full r-loop in the reverse
            # direction, independently of the native short projective loop.
            T = p-n
            require(n == T*T+1 and p == T*T+T+1, 'MNT4 ate family identities')
            evaluation = tuple(field.integer(v) for v in point)
            endpoint, raw = full_miller(n, g2, evaluation, field, a)
            require(endpoint is None and raw != field.zero, 'MNT4 reverse Tate endpoint')
            reverse = field.power(raw, (p**4-1)//n)
            candidate = element(image)
            require(candidate != field.one and field.power(candidate, n) == field.one and
                    field.power(candidate, 2*T % n) == reverse, 'MNT4 ate/full reverse Tate mismatch')
        else:
            require(pairing(point, g2, field, a, n) == element(image), 'MNT4 full pairing replay mismatch')
    return dict(valid=True, curve='mnt4-126', pairing=algorithm or 'tate', embedding_degree=4, full_denominators=True,
                full_final_exponent=True, g2_frobenius_eigenvalue_verified=True, complete_nfs=False)


if __name__ == '__main__':
    try:
        with Path(sys.argv[1]).open('rb') as stream: raw = stream.read(65537)
        require(len(raw) <= 65536, 'MNT4 certificate exceeds 64 KiB')
        print(json.dumps(audit(json.loads(raw)), indent=2))
    except (ValueError, TypeError, KeyError, IndexError, OSError) as error:
        sys.exit(f'Invalid MNT4 pairing: {error}')
