"""Independent BigInt quotient-ring audit of full Schirokauer vectors.

Checks exact maps, not independence of a projected unit basis or NFS relations.
"""
import hashlib
import json
import math
from pathlib import Path
import sys
from audit_polynomial import audit as audit_polynomial, CURVES, FIELDS, decimal, require


def multiply(a, b, poly, modulus):
    degree = len(poly)-1
    out = [0]*max(degree, len(a)+len(b)-1)
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            out[i+j] = (out[i+j]+x*y) % modulus
    inverse = pow(poly[-1], -1, modulus)
    for k in range(len(out)-1, degree-1, -1):
        scale = out[k]*inverse % modulus
        for i in range(degree):
            out[k-degree+i] = (out[k-degree+i]-scale*poly[i]) % modulus
    return out[:degree]


def full_map(coefficients, poly, order, exponent):
    modulus = order*order
    value = [1]+[0]*(len(poly)-2)
    base = multiply([1], [x % modulus for x in coefficients], poly, modulus)
    # Right-to-left exponentiation and generic squaring, independent of native
    # left-to-right fixed-width Montgomery and symmetric-square implementations.
    while exponent:
        if exponent & 1:
            value = multiply(value, base, poly, modulus)
        base = multiply(base, base, poly, modulus)
        exponent >>= 1
    value[0] = (value[0]-1) % modulus
    require(all(x % order == 0 for x in value), "input is not an ell-adic unit; division is not exact")
    return [x//order for x in value]


def class_bound(discriminant, degree):
    m = math.isqrt(abs(discriminant))
    if m*m < abs(discriminant):
        m += 1
    return m*(1+m.bit_length())**(degree-1)


def audit(certificate):
    require(isinstance(certificate, dict) and set(certificate) ==
            {"schema", "method", "polynomial_sha256", "polynomial", "coefficients", "sides"}, "wrong certificate fields")
    require(certificate["schema"] == "ecdlp-participant/sieve-schirokauer/v1" and
            certificate["method"] == "full-unramified-quotient-v1", "unsupported schema or method")
    polynomial = certificate["polynomial"]
    audit_polynomial(polynomial)
    canonical = {key: polynomial[key] for key in FIELDS}
    require(certificate["polynomial_sha256"] == hashlib.sha256(json.dumps(canonical, separators=(",", ":")).encode()).hexdigest(),
            "polynomial identity mismatch")
    require(isinstance(certificate["coefficients"], list) and 1 <= len(certificate["coefficients"]) <= 7, "wrong input length")
    coefficients = list(map(decimal, certificate["coefficients"]))
    order = CURVES[polynomial["curve"]][1]
    f, g = list(map(int, polynomial["f"])), list(map(int, polynomial["g"]))
    disc = g[1]*g[1]-4*g[0]*g[2]
    require(g[-1] % order and disc % order, "leading coefficient or discriminant vanishes at ell")
    degrees = [1 if order % 8 == 1 else 2, 1 if pow(disc % order, (order-1)//2, order) == 1 else 2]
    ranks = [1, int(disc > 0)]
    bounds = [class_bound(256, 4), class_bound(disc, 2)]
    require(all(0 < bound < order for bound in bounds), "class number bound does not prove coprimality")
    require(isinstance(certificate["sides"], list) and len(certificate["sides"]) == 2, "wrong side count")
    vectors = []
    for side, poly in enumerate((f, g)):
        exponent = order**degrees[side]-1
        vector = full_map(coefficients, poly, order, exponent)
        expected = dict(degree=len(poly)-1, residue_degree=degrees[side], exponent=format(exponent, "x"),
                        unit_rank=ranks[side], class_number_upper_bound=str(bounds[side]),
                        full_vector=[format(x, "x") for x in vector])
        record = certificate["sides"][side]
        require(isinstance(record, dict) and all(type(record.get(key)) is int for key in ("degree", "residue_degree", "unit_rank")),
                "side dimensions and ranks must be integers")
        require(record == expected, "map vector, exponent, rank or class bound mismatch")
        vectors.append(vector)
    return dict(valid=True, curve=polynomial["curve"], full_vector_dimensions=[4, 2], unit_ranks=ranks,
                unit_basis_certified=False, class_number_upper_bounds=list(map(str, bounds)))


if __name__ == "__main__":
    try:
        with Path(sys.argv[1]).open("rb") as source:
            raw = source.read(65537)
        require(len(raw) <= 65536, "Schirokauer certificate exceeds 64 KiB")
        print(json.dumps(audit(json.loads(raw)), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f"Invalid Schirokauer certificate: {error}")
