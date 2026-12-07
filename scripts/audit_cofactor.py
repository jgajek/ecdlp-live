"""Independently verify native prime proofs, saved splits and exact cofactor products.

Only Python's standard library is required. This is not a project proof verifier.
"""
import argparse
import json
import math
from pathlib import Path

BASES = (2, 325, 9375, 28178, 450775, 9780504, 1795265022)
LIMIT = 1 << 20


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fields(value, expected):
    require(type(value) is dict and set(value) == set(expected), "unexpected fields")


def integer(text):
    require(type(text) is str and 1 <= len(text) <= 78 and text.isascii() and text.isdecimal(),
            "invalid positive decimal integer")
    value = int(text)
    require(str(value) == text and 0 < value < 1 << 256, "noncanonical or out-of-range integer")
    return value


def exponent(value):
    require(type(value) is int and 1 <= value <= 256, "invalid exponent")
    return value


def prime64(n):
    if not 2 <= n < 1 << 64:
        return False
    if n == 2:
        return True
    if n % 2 == 0:
        return False
    d, s = n-1, 0
    while d % 2 == 0:
        d //= 2
        s += 1
    for base in BASES:
        if base % n == 0:
            continue
        x = pow(base, d, n)
        if x in (1, n-1):
            continue
        for _ in range(s-1):
            x = x*x % n
            if x == n-1:
                break
        else:
            return False
    return True


def audit(value):
    fields(value, ("schema", "number", "factors", "unresolved", "remainder", "prime_proofs",
                   "splits", "complete", "stop_reason", "work_used", "next_seed"))
    require(value["schema"] == "ecdlp-participant/sieve-cofactor/v1", "unknown schema")
    for name, maximum in (("prime_proofs", 1024), ("splits", 1024), ("factors", 256), ("unresolved", 256)):
        require(type(value[name]) is list and len(value[name]) <= maximum, "structural limit")
    require(type(value["complete"]) is bool and type(value["stop_reason"]) is str, "invalid metadata")
    for name in ("work_used", "next_seed"):
        require(type(value[name]) is int and 0 <= value[name] < 1 << 64, "invalid u64 telemetry")
    number = integer(value["number"])
    proved = set()
    previous = 0
    for entry in value["prime_proofs"]:
        fields(entry, ("number", "proof"))
        n = integer(entry["number"])
        require(n > previous, "unordered or duplicate prime proof")
        previous = n
        proof = entry["proof"]
        require(type(proof) is dict, "invalid prime proof")
        if proof.get("method") == "deterministic-mr64":
            fields(proof, ("method",))
            require(prime64(n), "invalid deterministic 64-bit prime proof")
        elif proof.get("method") == "pocklington":
            fields(proof, ("method", "divisors"))
            require(n >= 1 << 64 and type(proof["divisors"]) is list
                    and 1 <= len(proof["divisors"]) <= 256, "Pocklington dimensions")
            f, last = 1, 0
            witnesses = []
            for divisor in proof["divisors"]:
                fields(divisor, ("prime", "exponent", "witness"))
                q = integer(divisor["prime"])
                require(q > last and q in proved, "unproved or unordered Pocklington divisor")
                last = q
                f *= q**exponent(divisor["exponent"])
                require(f <= n-1, "Pocklington product overflow")
                witnesses.append((q, integer(divisor["witness"])))
            require((n-1) % f == 0 and f*f > n, "insufficient or nondividing factored part")
            for q, a in witnesses:
                require(2 <= a < n-1 and pow(a, n-1, n) == 1
                        and math.gcd(pow(a, (n-1)//q, n)-1, n) == 1, "invalid Pocklington witness")
        else:
            raise ValueError("unknown prime proof method")
        proved.add(n)
    previous = 0
    for split in value["splits"]:
        fields(split, ("number", "divisor"))
        n, d = integer(split["number"]), integer(split["divisor"])
        require(n > previous and 1 < d < n and n % d == 0, "invalid or unordered saved split")
        previous = n
    product, last = 1, 0
    for factor in value["factors"]:
        fields(factor, ("prime", "exponent"))
        q = integer(factor["prime"])
        require(q > last and q in proved, "unproved, duplicate or unordered factor")
        last = q
        product *= q**exponent(factor["exponent"])
        require(product <= number, "factor product exceeds input")
    remainder, last = 1, 0
    for text in value["unresolved"]:
        n = integer(text)
        require(n > 1 and n >= last, "invalid or unordered unresolved piece")
        last = n
        remainder *= n
        require(remainder <= number, "unresolved product exceeds input")
    require(remainder == integer(value["remainder"]) and product*remainder == number
            and value["complete"] == (remainder == 1), "incorrect product or completeness")
    return {"complete": value["complete"], "proved_factors": len(value["factors"]),
            "proved_primes": len(proved), "unresolved_pieces": len(value["unresolved"])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("certificate", type=Path)
    args = parser.parse_args()
    with args.certificate.open("rb") as stream:
        raw = stream.read(LIMIT+1)
    require(len(raw) <= LIMIT, "certificate exceeds 1 MiB")
    print(json.dumps(audit(json.loads(raw))))


if __name__ == "__main__":
    main()
