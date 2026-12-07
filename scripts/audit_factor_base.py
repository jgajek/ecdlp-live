"""Independent audit of ordinary simple affine factor-base roots and coverage.

Exceptional ideal arithmetic and unit maps are not supplied by this artifact.
"""
import hashlib
import json
from pathlib import Path
import sys
from audit_polynomial import audit as audit_polynomial, FIELDS as POLYNOMIAL_FIELDS


def require(condition, message):
    if not condition:
        raise ValueError(message)


def primes(bound):
    # Trial division is independent of the native Eratosthenes implementation.
    out = []
    for n in range(2, bound+1):
        for prime in out:
            if prime*prime > n:
                break
            if n % prime == 0:
                break
        else:
            out.append(n)
            continue
        if prime*prime > n:
            out.append(n)
    return out


def audit(base, brute_force=False):
    require(isinstance(base, dict) and set(base) == {"schema", "coverage", "polynomial_sha256", "polynomial", "bound", "sides"},
            "unknown or missing factor-base fields")
    require(base["schema"] == "ecdlp-participant/sieve-factor-base/v1", "unsupported schema")
    require(base["coverage"] == "ordinary-simple-affine/v1", "unsupported or overclaimed coverage")
    polynomial = base["polynomial"]
    audit_polynomial(polynomial)
    canonical = {key: polynomial[key] for key in POLYNOMIAL_FIELDS}
    digest = hashlib.sha256(json.dumps(canonical, separators=(",", ":")).encode()).hexdigest()
    require(base["polynomial_sha256"] == digest, "wrong embedded polynomial digest")
    bound = base["bound"]
    require(type(bound) is int and 2 <= bound <= 1000000, "invalid bound")
    require(not brute_force or bound <= 4096, "brute-force audit bound exceeds 4096")
    require(isinstance(base["sides"], list) and len(base["sides"]) == 2, "wrong side dimensions")
    rational_primes = primes(bound)
    prime_set = set(rational_primes)
    totals, exclusions = [], []
    for index, side in enumerate(base["sides"]):
        require(isinstance(side, dict) and set(side) == {"ordinary", "exceptional"}, "wrong side fields")
        require(isinstance(side["ordinary"], list) and isinstance(side["exceptional"], list), "wrong entry lists")
        require(len(side["ordinary"]) <= len(rational_primes) and len(side["exceptional"]) <= len(rational_primes), "too many entries")
        poly = list(map(int, polynomial["f" if index == 0 else "g"]))
        derivative = [i*a for i, a in enumerate(poly) if i]
        disc = 256 if index == 0 else poly[1]*poly[1]-4*poly[0]*poly[2]
        ordinary, exceptional = {}, {}
        for entries, target, keys in [(side["ordinary"], ordinary, {"prime", "roots"}),
                                      (side["exceptional"], exceptional,
                                       {"prime", "divides_leading_coefficient", "divides_discriminant"})]:
            previous = 0
            for entry in entries:
                require(isinstance(entry, dict) and set(entry) == keys, "wrong entry fields")
                prime = entry["prime"]
                require(type(prime) is int and prime in prime_set and prime > previous, "nonprime, duplicate, unordered or out-of-bound entry")
                previous = prime
                target[prime] = entry
        for prime in rational_primes:
            bad_lead, bad_disc = poly[-1] % prime == 0, disc % prime == 0
            if bad_lead or bad_disc:
                require(prime not in ordinary and prime in exceptional, "bad prime omitted or treated as ordinary")
                entry = exceptional[prime]
                require(type(entry["divides_leading_coefficient"]) is bool and type(entry["divides_discriminant"]) is bool,
                        "exception flags must be booleans")
                require(entry["divides_leading_coefficient"] == bad_lead and entry["divides_discriminant"] == bad_disc,
                        "wrong exceptional-prime classification")
                continue
            require(prime not in exceptional, "ordinary prime incorrectly excluded")
            evaluate = lambda coefficients, x: sum(a*pow(x, i, prime) for i, a in enumerate(coefficients)) % prime
            if brute_force or prime == 2:
                expected = [x for x in range(prime) if evaluate(poly, x) == 0]
                count = len(expected)
            else:
                expected = None
                count = (4 if prime % 8 == 1 else 0) if index == 0 else (2 if pow(disc % prime, (prime-1)//2, prime) == 1 else 0)
            require((prime in ordinary) == bool(count), "missing or excess ordinary-prime entry")
            if not count:
                continue
            roots = ordinary[prime]["roots"]
            require(isinstance(roots, list) and len(roots) == count, "incomplete or excess root list")
            require(all(type(x) is int and 0 <= x < prime for x in roots) and roots == sorted(set(roots)), "duplicate, unordered or nonreduced root")
            require(all(evaluate(poly, x) == 0 and evaluate(derivative, x) != 0 for x in roots), "invalid or nonsimple root")
            require(expected is None or roots == expected, "roots differ from independent exhaustive enumeration")
        totals.append(sum(len(entry["roots"]) for entry in ordinary.values()))
        exclusions.append(len(exceptional))
    return dict(valid=True, curve=polynomial["curve"], bound=bound, ordinary_ideals=totals,
                exceptional_primes=exclusions, complete_nfs_factor_base=False)


if __name__ == "__main__":
    try:
        with Path(sys.argv[1]).open("rb") as source:
            raw = source.read(64*1024*1024+1)
        require(len(raw) <= 64*1024*1024, "factor base exceeds 64 MiB")
        print(json.dumps(audit(json.loads(raw)), indent=2))
    except (ValueError, TypeError, OSError, IndexError, KeyError) as error:
        sys.exit(f"Invalid factor base: {error}")
