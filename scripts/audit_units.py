"""Independent compact Pell-witness and normalized Schirokauer-map audit.

Replays the continued fraction with Python integers; never expands a huge unit.
An unfinished prefix is valid progress, not a certified quadratic projection.
"""
import hashlib
import json
import math
from pathlib import Path
import sys
from audit_polynomial import audit as audit_polynomial, FIELDS, decimal, hex_value, require, resultant
from audit_schirokauer import class_bound, full_map

UNIT = "ecdlp-participant/sieve-unit-maps/v1"
PROJECTED = "ecdlp-participant/sieve-projected-maps/v1"


def fields(record, keys):
    require(isinstance(record, dict) and set(record) == set(keys), "unknown or missing fields")


def unit_map(vector, order):
    projection = next((i for i, x in enumerate(vector) if x), None)
    return dict(full_vector=[format(x, "x") for x in vector], projection=projection,
                inverse_image=format(pow(vector[projection], -1, order), "x") if projection is not None else None)


def check_map(actual, expected):
    fields(actual, ("full_vector", "projection", "inverse_image"))
    require(actual["projection"] is None or type(actual["projection"]) is int, "projection must be an integer")
    require(actual == expected, "unit vector, projection or inverse mismatch")


def prepare(certificate):
    fields(certificate, ("schema", "method", "polynomial_sha256", "polynomial", "steps", "state", "period_complete",
                         "quadratic_norm", "quadratic_residue_coefficients", "quartic", "quadratic", "complete", "stop_reason"))
    require(certificate["schema"] == UNIT and certificate["method"] == "phi8-pell-continued-fraction/v1", "unsupported unit-map method")
    polynomial = certificate["polynomial"]
    audit_polynomial(polynomial)
    canonical = {key: polynomial[key] for key in FIELDS}
    require(certificate["polynomial_sha256"] == hashlib.sha256(json.dumps(canonical, separators=(",", ":")).encode()).hexdigest(),
            "polynomial identity mismatch")
    f, g = [list(map(decimal, polynomial[key])) for key in ("f", "g")]
    order = int(polynomial["subgroup_order"], 16)
    modulus = order*order
    discriminant = g[1]*g[1]-4*g[0]*g[2]
    require(1 < discriminant < 2**128 and math.isqrt(discriminant)**2 != discriminant, "unsupported real quadratic discriminant")
    require(f == [1, 0, 0, 0, 1] and resultant(f, [1, 1, 0, -1]) == 1, "unproved quartic unit")
    require(g[2] % order and discriminant % order, "leading coefficient or discriminant vanishes at ell")
    require(all(0 < bound < order for bound in [class_bound(256, 4), class_bound(discriminant, 2)]),
            "class bound does not prove coprimality")
    symbol = pow(discriminant % order, (order-1)//2, order)
    require(symbol in (1, order-1), "invalid residue degree")
    degrees = [1 if order % 8 == 1 else 2, 1 if symbol == 1 else 2]
    steps = certificate["steps"]
    require(type(steps) is int and 0 <= steps <= 100000000, "unit witness exceeds term limit")
    state = certificate["state"]
    fields(state, ("m", "d", "a", "convergents"))
    require(all(0 <= decimal(state[k]) < 2**128 for k in ("m", "d", "a")), "invalid continued-fraction state")
    require(isinstance(state["convergents"], list) and len(state["convergents"]) == 4, "invalid convergent dimensions")
    for value in state["convergents"]:
        hex_value(value, modulus)
    root = math.isqrt(discriminant)
    m, denominator, a = 0, 1, root
    p, oldp, q, oldq = 1, 0, 0, 1
    for step in range(steps):
        require(step == 0 or denominator != 1, "claimed terms pass the first Pell period")
        previous_a = a
        m = denominator*a-m
        denominator, remainder = divmod(discriminant-m*m, denominator)
        require(remainder == 0 and denominator > 0, "nonexact continued-fraction division")
        a = (root+m)//denominator
        p, oldp = (previous_a*p+oldp) % modulus, p
        q, oldq = (previous_a*q+oldq) % modulus, q
    expected = dict(m=str(m), d=str(denominator), a=str(a), convergents=[format(x, "x") for x in (p, oldp, q, oldq)])
    require(state == expected, "continued-fraction prefix mismatch")
    period = steps > 0 and denominator == 1
    require(type(certificate["period_complete"]) is bool and certificate["period_complete"] == period, "wrong period flag")
    quartic = unit_map(full_map([1, 1, 0, -1], f, order, order**degrees[0]-1), order)
    check_map(certificate["quartic"], quartic)
    quadratic = coefficients = norm = None
    if period:
        require(m == root and a == 2*root, "invalid period endpoint")
        norm = (-1)**steps
        require((p*p-discriminant*q*q-norm) % modulus == 0, "Pell norm residue mismatch")
        coefficients = [(p+g[1]*q) % modulus, 2*g[2]*q % modulus]
        quadratic = unit_map(full_map(coefficients, g, order, order**degrees[1]-1), order)
        check_map(certificate["quadratic"], quadratic)
    else:
        require(certificate["quadratic"] is None, "unfinished prefix has a quadratic unit map")
    require(certificate["quadratic_residue_coefficients"] == ([format(x, "x") for x in coefficients] if coefficients else None),
            "incorrect residue representation of Pell unit")
    require(certificate["quadratic_norm"] is None or type(certificate["quadratic_norm"]) is int, "norm sign must be an integer")
    require(certificate["quadratic_norm"] == norm, "incorrect exact norm sign")
    complete = quartic["projection"] is not None and quadratic is not None and quadratic["projection"] is not None
    require(type(certificate["complete"]) is bool and certificate["complete"] == complete, "unproved completeness claim")
    reason = certificate["stop_reason"]
    require(reason == ("complete" if complete else "zero-unit-map") if period else
            reason in ("work-limit", "time-limit", "interrupted", "total-limit"), "invalid stop reason")
    return order, [f, g], degrees, [quartic, quadratic]


def audit(certificate):
    require(isinstance(certificate, dict), "expected a certificate object")
    if certificate.get("schema") == PROJECTED:
        fields(certificate, ("schema", "unit_maps", "coefficients", "full_vectors", "projected"))
        order, polynomials, degrees, maps = prepare(certificate["unit_maps"])
        require(certificate["unit_maps"]["complete"], "both unit projections must be certified")
        coefficients = certificate["coefficients"]
        require(isinstance(coefficients, list) and 1 <= len(coefficients) <= 7, "invalid projected input length")
        coefficients = list(map(decimal, coefficients))
        vectors = [full_map(coefficients, poly, order, order**degree-1) for poly, degree in zip(polynomials, degrees)]
        projected = [format(vector[record["projection"]]*int(record["inverse_image"], 16) % order, "x")
                     for vector, record in zip(vectors, maps)]
        require(certificate["full_vectors"] == [[format(x, "x") for x in v] for v in vectors] and certificate["projected"] == projected,
                "incorrect full or normalized projected maps")
        return dict(valid=True, normalized_unit_maps=projected, complete_nfs=False)
    prepare(certificate)
    return dict(valid=True, curve=certificate["polynomial"]["curve"], steps=certificate["steps"],
                period_complete=certificate["period_complete"], unit_maps_certified=certificate["complete"], complete_nfs=False)


if __name__ == "__main__":
    try:
        with Path(sys.argv[1]).open("rb") as stream:
            raw = stream.read(65537)
        require(len(raw) <= 65536, "unit-map input exceeds 64 KiB")
        print(json.dumps(audit(json.loads(raw)), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f"Invalid unit maps: {error}")
