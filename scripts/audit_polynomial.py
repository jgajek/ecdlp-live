"""Independent integer/Fraction verification of native SS Fp2 polynomial certificates.

This checks polynomial setup, not NFS relations, logarithms or an ecdlp.live proof.
"""
from fractions import Fraction
import json
import math
from pathlib import Path
import random
import sys

# Fixed parameters from the pinned ecdlp-core curve definitions, independent of
# the certificate under review.
CURVES = {
    "ss-192": (0xa51058bcd34160fc58257cbb0a1d6caa51175124e9fb106b, 0x2944162f34d0583f16095f2ec2875b2a9445d4493a7ec41b),
    "ss-256": (0xaf3284467eae6496fafdf4d5083dd823803c95d4be09905c5002cfd9e54d458b, 0x2bcca1119fab9925bebf7d35420f7608e00f25752f8264171400b3f679535163),
    "ss-36": (2**38-3213, 0xffffffcdd),
    "ss-52": (2**54-1341, 0xffffffffffeb1),
    "ss-128": (0x91e871f6ce770231df3fcc62d6ef8a9b, 0x247a1c7db39dc08c77cff318b5bbe2a7),
    "ss-68": (0xc9a5eb21bf1ad0167, 0xeefd8873d903557),
    "ss-224": (0xb58d5eb90ae6ae40242a7206f06e0fc53ed251897ca7a10c8a91a81b, 0x2d6357ae42b9ab90090a9c81bc1b83f14fb494625f29e84322a46a07),
    "ss-320": (0xe2af2849c7f34136bc504ee7c6df83c25199bc51672ef7e662e8a69d24194c40ffa0eb2faa743df3, 0x38abca1271fcd04daf1413b9f1b7e0f094666f1459cbbdf998ba29a7490653103fe83acbea9d0f7d),
    "ss-384": (0xbaec132c88743609ff6b1efa5bd37a5e2db0d1668e9e29d1cacaa4b0db95460c0de5ca65547e047d5a7c7ebb7431238b, 0x2ebb04cb221d0d827fdac7be96f4de978b6c3459a3a78a7472b2a92c36e5518303797299551f811f569f1faedd0c48e3),
    "ss-512": (0xb37b0f66791cecccab01f7a0339b81ef06870b10af4ad39bfc72ec66ba83e158cc1dee19f691a4a703ae0c117ff472aed89b2d738cf40399c26210aee9dcb5db, 0x2cdec3d99e473b332ac07de80ce6e07bc1a1c2c42bd2b4e6ff1cbb19aea0f85633077b867da46929c0eb83045ffd1cabb626cb5ce33d00e67098842bba772d77),
}
FIELDS = ("schema", "method", "curve", "characteristic", "subgroup_order", "quadratic_constant",
          "sqrt_2c", "f", "g", "common_factor", "lattice_basis", "root_in_pairing_field", "resultant")
KEYS = set(FIELDS)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def decimal(s):
    require(isinstance(s, str) and len(s) <= 79, "invalid integer encoding")
    try:
        n = int(s, 10)
    except ValueError as error:
        raise ValueError("invalid decimal integer") from error
    require(str(n) == s and abs(n).bit_length() <= 256, "noncanonical or oversized integer")
    return n


def hex_value(s, p):
    require(isinstance(s, str) and len(s) <= (p.bit_length()+3)//4, "invalid hex encoding")
    try:
        n = int(s, 16)
    except ValueError as error:
        raise ValueError("invalid hexadecimal integer") from error
    require(0 <= n < p and format(n, "x") == s, "noncanonical or unreduced hex value")
    return n


def array(value, length, convert):
    require(isinstance(value, list) and len(value) == length, "wrong array dimensions")
    return [convert(x) for x in value]


def remainder(poly, divisor, p):
    poly = [x % p for x in poly]
    inverse = pow(divisor[-1], -1, p)
    while len(poly) >= len(divisor):
        shift = len(poly)-len(divisor)
        scale = poly[-1]*inverse % p
        for i, x in enumerate(divisor):
            poly[i+shift] = (poly[i+shift]-scale*x) % p
        poly.pop()
    return poly


def resultant(f, g):
    # Ordinary rational Gaussian elimination, independent of native Bareiss.
    m, n = len(f)-1, len(g)-1
    matrix = [[Fraction(0)]*(m+n) for _ in range(m+n)]
    for row in range(n):
        matrix[row][row:row+m+1] = map(Fraction, reversed(f))
    for row in range(m):
        matrix[n+row][row:row+n+1] = map(Fraction, reversed(g))
    det = Fraction(1)
    for column in range(m+n):
        pivot = next((r for r in range(column, m+n) if matrix[r][column]), None)
        if pivot is None:
            return 0
        if pivot != column:
            matrix[pivot], matrix[column] = matrix[column], matrix[pivot]
            det = -det
        value = matrix[column][column]
        det *= value
        matrix[column] = [x/value for x in matrix[column]]
        for row in range(column+1, m+n):
            scale = matrix[row][column]
            matrix[row] = [x-scale*y for x, y in zip(matrix[row], matrix[column])]
    require(det.denominator == 1, "nonintegral resultant")
    return det.numerator


def audit(certificate):
    require(isinstance(certificate, dict) and set(certificate) == KEYS, "unknown/missing certificate fields")
    narrow = (certificate['schema'],certificate['method']) == ('ecdlp-participant/sieve-fp2-polynomial/v2','cyclotomic8-conjugation-lattice-v2')
    wide = (certificate['schema'],certificate['method']) == ('ecdlp-participant/sieve-fp2-polynomial/v3','cyclotomic8-conjugation-lattice-v3')
    expanded = narrow or wide
    require(expanded or (certificate['schema'],certificate['method']) == ('ecdlp-participant/sieve-fp2-polynomial/v1','cyclotomic8-conjugation-gauss-v1'), 'unsupported schema/method')
    require(certificate["curve"] in CURVES, "unsupported curve")
    p, order = CURVES[certificate["curve"]]
    require(certificate["characteristic"] == format(p, "x") and certificate["subgroup_order"] == format(order, "x"),
            "curve parameter mismatch")
    c = certificate["quadratic_constant"]
    require(type(c) is int and c == (-1 if p % 8 == 3 else 1), "invalid conjugation sign")
    s = hex_value(certificate["sqrt_2c"], p)
    require(0 < s <= p-s and s*s % p == (2*c) % p, "invalid conjugation root")
    psi = array(certificate["common_factor"], 3, lambda x: hex_value(x, p))
    require(psi == [c % p, s, 1], "wrong common factor")
    require(pow((s*s-4*c) % p, (p-1)//2, p) == p-1, "reducible common quadratic")
    a, b = array(certificate["lattice_basis"], 2, lambda row: array(row, 2, decimal))
    dot = lambda a, b: sum(x*y for x, y in zip(a, b))
    for vector in (a, b):
        require(all(abs(x) <= p for x in vector) and (vector[0]-s*vector[1]) % p == 0, "invalid lattice membership")
    norm = dot(a, a)
    require(abs(a[0]*b[1]-a[1]*b[0]) == p, "wrong lattice determinant")
    require(0 < norm <= dot(b, b) and 2*abs(dot(a, b)) <= norm and 3*norm*norm <= 4*p*p,
            "lattice basis is not Gauss reduced")
    u, v = a
    require(v > 0 and math.gcd(u, v) == 1, "nonprimitive polynomial coefficients")
    f = array(certificate["f"], 5, decimal)
    g = array(certificate["g"], 3, decimal)
    require(f == [1, 0, 0, 0, 1] and g[0] == c*g[2] and (expanded or g == [c*v,u,v]), "polynomial coefficient mismatch")
    u,v = g[1],g[2]
    require(v>0 and math.gcd(u,v)==1 and (not expanded or max(abs(x).bit_length() for x in g)<=(256 if wide else 128)), 'invalid bounded primitive quadratic')
    require(v%p and (u-s*v)%p==0,'selected quadratic is outside the reconstruction lattice')
    shifted = [sum(f[j]*math.comb(j, k) for j in range(k, 5)) for k in range(5)]
    require(shifted[-1] % 2 and all(x % 2 == 0 for x in shifted[:-1]) and shifted[0] % 4 != 0,
            "f(X+1) does not supply the Eisenstein irreducibility proof")
    disc = u*u-4*c*v*v
    require(disc < 0 or math.isqrt(disc)**2 != disc, "g is reducible over Q")
    require(all(x == 0 for x in remainder(f, psi, p)) and all(x == 0 for x in remainder(g, psi, p)),
            "polynomials do not share the certified factor")
    multiple,norm_residue = divmod(abs(u*u-2*c*v*v),p)
    expected=(multiple*p)**2
    require(not norm_residue and 1<=multiple<=(65536 if expanded else 1) and math.gcd(multiple,order)==1 and
            resultant(f,g)==expected and certificate['resultant']==str(expected), 'invalid bounded p-squared resultant multiplier')
    alpha = array(certificate["root_in_pairing_field"], 2, lambda x: hex_value(x, p))
    require(alpha == [(-s*pow(2, -1, p)) % p, s*pow(2, -1, p) % p], "wrong pairing-field root")

    def multiply(a, b):
        return [(a[0]*b[0]-a[1]*b[1]) % p, (a[0]*b[1]+a[1]*b[0]) % p]

    def evaluate(poly):
        out = [0, 0]
        for x in reversed(poly):
            out = multiply(out, alpha)
            out[0] = (out[0]+x) % p
        return out

    require(multiply(alpha, alpha) == [0, (-c) % p] and evaluate(f) == [0, 0] and evaluate(g) == [0, 0],
            "common-factor field embedding failed")
    encode = lambda z: [(z[0]+z[1]) % p, (c*s*z[1]) % p]
    decode = lambda z: [(z[0]+z[1]*alpha[0]) % p, z[1]*alpha[1] % p]
    rng = random.Random(17)
    for _ in range(64):
        x, y = [rng.randrange(p), rng.randrange(p)], [rng.randrange(p), rng.randrange(p)]
        xx, yy = encode(x), encode(y)
        product = remainder([xx[0]*yy[0], xx[0]*yy[1]+xx[1]*yy[0], xx[1]*yy[1]], psi, p)
        require(decode(xx) == x and encode(multiply(x, y)) == product, "field isomorphism arithmetic mismatch")
    return dict(valid=True, scope="polynomial setup only", curve=certificate["curve"], characteristic_bits=p.bit_length(),
                degrees=[4, 2], maximum_coefficient_bits=max(abs(x).bit_length() for x in g), resultant=str(expected))


if __name__ == "__main__":
    try:
        with Path(sys.argv[1]).open("rb") as source:
            raw = source.read(65537)
        require(len(raw) <= 65536, "polynomial certificate exceeds 64 KiB")
        print(json.dumps(audit(json.loads(raw)), indent=2))
    except (ValueError, TypeError, OSError, IndexError) as error:
        sys.exit(f"Invalid polynomial certificate: {error}")
