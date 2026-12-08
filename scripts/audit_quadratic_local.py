"""Check proposed quadratic exceptional-ideal formulas against p-adic lifts.

This is a development oracle, not a native solver or a field-log certificate.
All sampled coefficient pairs are primitive and have nonsquare discriminant.
"""
import json
import hashlib
import math
import struct
from collections import Counter
from audit_quadratic_exceptions import contribution
primes = [2, 3, 5, 7, 11, 13, 17, 19]

def val(n, p, cap=1000):
    if not n:
        return cap
    n = abs(n)
    e = 0
    while n % p == 0:
        n //= p
        e += 1
    return e

def lift(root, p, f, df, levels=20):
    m = p
    for _ in range(1, levels):
        require(f(root) % m == 0, 'quadratic local valuation invariant failed')
        root += -f(root) // m * pow(df(root), -1, p) % p * m
        m *= p
    require(f(root) % m == 0, 'final Hensel root does not satisfy its polynomial')
    return root

def require(ok, reason):
    if not ok:
        raise ValueError(reason)

def audit():
    counts = Counter()
    checks = 0
    vectors = hashlib.sha256()
    positive = 0
    for v in range(1, 25):
        for u in range(-24, 25):
            if math.gcd(u, v) != 1:
                continue
            d = u * u + 4 * v * v
            if math.isqrt(d) ** 2 == d:
                continue
            for p in primes:
                if v % p and d % p:
                    continue
                if v % p == 0:
                    kind = 'leading'
                    e = val(v, p)
                    roots = [lift(0, p, lambda z: z * z + u * z - v * v, lambda z: 2 * z + u), lift(-u % p, p, lambda z: z * z + u * z - v * v, lambda z: 2 * z + u)]
                elif p == 2:
                    require(u % 2 == 0 and v % 2 == 1, 'quadratic local valuation invariant failed')
                    m = d // 4
                    if m % 8 == 1:
                        kind = 'two-split'
                        roots = [lift(r, 2, lambda z: z * z - z + (1 - m) // 4, lambda z: 2 * z - 1) for r in [0, 1]]
                    elif m % 8 == 5:
                        kind = 'two-inert'
                    else:
                        kind = 'two-ramified'
                else:
                    e = val(d, p)
                    t = e // 2
                    m = d // p ** (2 * t)
                    if e % 2:
                        kind = 'odd-ramified'
                    elif pow(m % p, (p - 1) // 2, p) == p - 1:
                        kind = 'odd-inert-conductor'
                    else:
                        kind = 'odd-split-conductor'
                        z = min((r for r in range(1, p) if r * r % p == m % p))
                        roots = [lift(r, p, lambda y: y * y - m, lambda y: 2 * y) for r in [z, p - z]]
                for a in range(-8, 9):
                    for b in range(1, 9):
                        if math.gcd(abs(a), b) != 1:
                            continue
                        g = v * (a * a - b * b) - u * a * b
                        if not g:
                            continue
                        n = val(g, p)
                        checks += 1
                        counts[kind] += 1
                        if kind == 'leading':
                            actual = [val(v * a + b * r, p) - e for r in roots]
                            expected = [n, -e] if a % p == 0 else [0, n - e] if b % p == 0 else [0, -e]
                            require(actual == expected, (u, v, p, a, b, n, actual, expected))
                        elif kind == 'two-split':
                            aa = v * a - (u // 2 + 1) * b
                            values = [val(aa + 2 * b * r, 2) for r in roots]
                            require(sum(values) == n, 'quadratic local valuation invariant failed')
                            expected = 0
                            if n:
                                require(n >= 3 and a % 2 and b % 2 and (aa % 2 == 0), 'quadratic local valuation invariant failed')
                                tag = aa // 2 % 2
                                expected = (n - 2) * (1 if tag == 0 else -1)
                            require(values[0] - values[1] == expected, (u, v, p, a, b, n, values, expected))
                        elif kind == 'two-inert':
                            require(n in [0, 2], (u, v, a, b, n))
                        elif kind == 'two-ramified':
                            require(n in [0, 1], (u, v, a, b, n))
                        elif kind == 'odd-ramified':
                            aa = 2 * v * a - u * b
                            s = val(aa, p)
                            expected = 2 * s if s <= t else 2 * t + 1
                            require(n == expected, (u, v, p, a, b, n, expected))
                        elif kind == 'odd-inert-conductor':
                            expected = 2 * min(val(2 * v * a - u * b, p), t)
                            require(n == expected, (u, v, p, a, b, n, expected))
                        else:
                            aa = 2 * v * a - u * b
                            values = [val(aa + b * p ** t * r, p) for r in roots]
                            require(sum(values) == n, (u, v, p, a, b, n, values))
                            if n <= 2 * t:
                                expected = 0
                                require(n % 2 == 0, 'quadratic local valuation invariant failed')
                            else:
                                require(aa % p ** t == 0, 'quadratic local valuation invariant failed')
                                branch = 0 if (aa // p ** t + b * z) % p == 0 else 1
                                require((aa // p ** t + b * [z, p - z][branch]) % p == 0, 'quadratic local valuation invariant failed')
                                expected = (n - 2 * t) * (1 if branch == 0 else -1)
                            require(values[0] - values[1] == expected, (u, v, p, a, b, n, values, expected))
                        if n:
                            if kind == 'leading':
                                signed = actual[0] - actual[1] - e
                                tag = 0 if signed > 0 else p
                            elif kind in ('two-split', 'odd-split-conductor'):
                                signed = values[0] - values[1]
                                tag = (0 if signed > 0 else 1) if kind == 'two-split' else (z if signed > 0 else p-z if signed < 0 else p)
                            else:
                                signed, tag = 0, 0
                            require(contribution([-v, u, v], p, a, b, n) == (tag, signed),
                                    ('independent local auditor mismatch', u, v, p, a, b, n))
                            vectors.update(struct.pack('<iIQiIIIQi', u, v, p, a, b, n, 0, tag, signed))
                            positive += 1
    report = dict(primitive_local_cases=checks, branches=dict(counts), hensel_levels=20, coefficient_range=dict(v=[1, 24], u=[-24, 24]), physical_range=dict(a=[-8, 8], b=[1, 8]), scope='Independent integer/Hensel oracle for exceptional quadratic ideal decomposition. Native journal, equation and field-log integration are validated separately.')
    report['positive_norm_cases'] = positive
    report['positive_vectors_sha256'] = vectors.hexdigest()
    report['vector_encoding'] = '<iIQiIIIQi: u, v, prime, a, b, norm_exponent, reserved_zero, branch_tag, signed_log_exponent; positive norm valuations only, loop order v/u/prime/a/b'
    return report
if __name__ == '__main__':
    print(json.dumps(audit(), indent=2))
