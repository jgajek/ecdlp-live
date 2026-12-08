"""Independent local ideal contributions for the native quadratic anti-log mode.

Split contributions are measured from lifted branch valuations, rather than
using the native cancellation formulas. This is not a full NFS solver.
"""
from functools import lru_cache
import math

from audit_cofactor import prime64
from audit_ecdsa import modular_sqrt
from audit_polynomial import require


def valuation(n, p):
    require(n != 0, 'zero input to finite local valuation')
    e = 0
    while n % p == 0:
        n //= p
        e += 1
    return e


def lift(root, p, f, derivative, levels):
    modulus = p
    for _ in range(1, levels):
        require(f(root) % modulus == 0, 'invalid local root lift')
        root += ((-f(root) // modulus) * pow(derivative(root), -1, p) % p) * modulus
        modulus *= p
    require(f(root) % modulus == 0, 'final local root lift failed')
    return root


@lru_cache(maxsize=4096)
def classify(u, v, p):
    d = u*u + 4*v*v
    if v % p and d % p:
        return None
    require(2 <= p <= 10**12 and prime64(p), 'unproved quadratic exceptional prime')
    if v % p == 0:
        return 'leading', valuation(v, p)
    if p == 2:
        return ('two-split', 0) if (d//4) % 8 == 1 else ('fixed', 0)
    e = valuation(d, p)
    if e % 2:
        return 'fixed', 0
    t = e//2
    m = d//p**(2*t)
    if pow(m % p, (p-1)//2, p) != 1:
        return 'fixed', 0
    z = modular_sqrt(m % p, p)
    return 'odd-split', (t, min(z, p-z), m)


def contribution(g, p, a, b, exponent):
    return _contribution(g, p, a, b, exponent, 192)


def contribution_big(g, p, a, b, exponent):
    """Target lifts; collection journals retain their separate 192-bit cap."""
    return _contribution(g, p, a, b, exponent, 2**31-1)


def _contribution(g, p, a, b, exponent, maximum):
    v, u = g[2], g[1]
    require(g[0] == -v and v > 0 and math.gcd(u, v) == 1, 'unsupported exceptional polynomial')
    local = classify(u, v, p)
    if local is None:
        return None
    require(b > 0 and math.gcd(a, b) == 1 and type(exponent) is int and 1 <= exponent <= maximum,
            'invalid exceptional pair or exponent')
    norm = v*(a*a-b*b)-u*a*b
    require(norm and exponent <= abs(norm).bit_length() and valuation(norm, p) == exponent,
            'wrong exceptional norm valuation')
    kind, data = local
    if kind == 'fixed':
        return 0, 0
    # More precision than any possible branch cancellation at the supplied
    # exact norm valuation. Integers, including signed coefficients, stay exact.
    if kind == 'leading':
        levels = exponent + 2*data + 3
        roots = [lift(r, p, lambda x: x*x+u*x-v*v, lambda x: 2*x+u, levels)
                 for r in (0, -u % p)]
        vals = [valuation(a*v+b*r, p)-data for r in roots]
        signed = vals[0]-vals[1]-data
        require(abs(signed) == exponent, 'leading branch valuation mismatch')
        return (0 if signed > 0 else p), signed
    if kind == 'two-split':
        m = u*u//4+v*v
        aa = v*a-(u//2+1)*b
        roots = [lift(r, 2, lambda x: x*x-x+(1-m)//4, lambda x: 2*x-1, exponent+4)
                 for r in (0, 1)]
        vals = [valuation(aa+2*b*r, 2) for r in roots]
        require(sum(vals) == exponent, 'split-two norm mismatch')
        signed = vals[0]-vals[1]
        require(abs(signed) == exponent-2, 'split-two scalar mismatch')
        return (0 if signed > 0 else 1), signed
    t, z, m = data
    aa = 2*v*a-u*b
    roots = [lift(r, p, lambda x: x*x-m, lambda x: 2*x, exponent+2*t+3)
             for r in (z, p-z)]
    vals = [valuation(aa+b*p**t*r, p) for r in roots]
    require(sum(vals) == exponent, 'split conductor norm mismatch')
    signed = vals[0]-vals[1]
    return (z if signed > 0 else p-z if signed < 0 else p), signed
