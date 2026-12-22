"""Check pinned SS-192 factor-base-q archives and their full divisor core.

This checks archive bytes, journal frames, physical-row consistency, and the
necessary divisor kernel. The separate native and independent relation audits
in README.md check the mathematics of each saved row.
"""

import importlib.util
import json
import math
from collections import defaultdict, deque
from pathlib import Path


HERE = Path(__file__).resolve().parent
PRIOR_PATH = HERE.parent / "ss192-quadratic-special-q-2026-12-22" / "full_divisor_core.py"
SPEC = importlib.util.spec_from_file_location("ss192_prior_core", PRIOR_PATH)
PRIOR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PRIOR)

LARGE = (
    HERE / "q50000-100000-j4096-r512-lp1.zip",
    "d9e76a6a2ba2cc2e7296d15ed76baa3aeee480bc72aad490ef9c4d4e14f1c9a5",
)
SMALL = (
    HERE / "q50000-60000-j64-r512-lp2.zip",
    "456512da8f214e03b880dfccb930eea687ccf794608ce009449f01f213fc5951",
)


def rows_from(archives):
    unique = {}
    raw_rows = 0
    for path, digest in archives:
        for row in PRIOR.archive_rows(path, digest):
            raw_rows += 1
            position = row["a"], row["b"]
            value = {key: item for key, item in row.items() if key != "index"}
            if position in unique and unique[position] != value:
                raise ValueError(f"conflicting physical relation: {position}")
            unique[position] = value
    return unique, raw_rows


def divisor_result(rows):
    divisors = []
    incidence = defaultdict(set)
    for index, row in enumerate(rows.values()):
        divisor = {(0, 0): -1}  # The common quadratic denominator ideal J.
        for power in row["powers"][1]:
            key = power["prime"], power["root"]
            divisor[key] = divisor.get(key, 0) + power["exponent"]
        divisor = {key: exponent for key, exponent in divisor.items() if exponent}
        divisors.append(divisor)
        for key in divisor:
            incidence[key].add(index)

    above_base = {key: uses for key, uses in incidence.items() if key[0] > 100000}
    singletons = {key for key, uses in above_base.items() if len(uses) == 1}
    active = set(range(len(divisors)))
    pending = deque(key for key, uses in incidence.items() if len(uses) == 1)
    noninvertible = 0
    while pending:
        key = pending.popleft()
        if len(incidence[key]) != 1:
            continue
        index = next(iter(incidence[key]))
        if index not in active:
            continue
        if math.gcd(abs(divisors[index][key]), PRIOR.ORDER) != 1:
            noninvertible += 1
            continue
        active.remove(index)
        for column in divisors[index]:
            incidence[column].remove(index)
            if len(incidence[column]) == 1:
                pending.append(column)

    return {
        "unique_physical_rows": len(rows),
        "above_base_quadratic_ideals": len(above_base),
        "singleton_above_base_quadratic_ideals": len(singletons),
        "residual_full_divisor_rows": len(active),
        "noninvertible_singletons": noninvertible,
    }


def main():
    prior, prior_raw = rows_from(PRIOR.ARCHIVES)
    if (len(prior), prior_raw) != (26506, 28160):
        raise ValueError("prior archive row counts changed")

    pilot_results = {}
    pilot_rows = {}
    for label, archive, expected in (
        ("one_large_prime", LARGE, (23596, 18440, 44, 18396)),
        ("two_large_primes", SMALL, (6126, 6114, 28, 6086)),
    ):
        rows, raw = rows_from((archive,))
        overlap = sum(position in prior for position in rows)
        actual = raw, len(rows), overlap, len(rows) - overlap
        if actual != expected:
            raise ValueError(f"{label} row counts changed: {actual}")
        combined = dict(prior)
        combined.update(rows)
        pilot_results[label] = {"raw_rows": raw, "unique_rows": len(rows),
                                "overlap_prior": overlap, "new_rows": len(rows) - overlap,
                                **divisor_result(combined)}
        pilot_rows[label] = rows

    # The one-large-prime rows from the first 64 q jobs are contained in the
    # larger campaign; the two-large-prime pilot adds its other accepted rows.
    contained = [row for row in pilot_rows["two_large_primes"].values()
                 if sum(power["exponent"] for power in row["powers"][1]
                        if power["prime"] > 100000) <= 1]
    if len(contained) != 340 or any(
        pilot_rows["one_large_prime"].get((row["a"], row["b"])) != row
        for row in contained
    ):
        raise ValueError("matched first-64-job rows changed")

    all_rows = dict(prior)
    all_rows.update(pilot_rows["one_large_prime"])
    all_rows.update(pilot_rows["two_large_primes"])
    bounded = {}
    for bound, expected_new in ((200000, 496), (1000000, 1386),
                                (100000000, 6230), (10000000000, 18396)):
        selected = {
            position: row for position, row in pilot_rows["one_large_prime"].items()
            if all(power["prime"] <= bound for power in row["powers"][1]
                   if power["prime"] > 100000)
        }
        combined = dict(prior)
        combined.update(selected)
        core = divisor_result(combined)
        new_rows = len(combined) - len(prior)
        if new_rows != expected_new or core["residual_full_divisor_rows"] != 0:
            raise ValueError(f"large-prime-bound diagnostic changed: {bound}")
        bounded[str(bound)] = {"new_rows": new_rows,
                              "residual_full_divisor_rows": core["residual_full_divisor_rows"]}
    result = {"pilot_results": pilot_results, "all_archives": divisor_result(all_rows),
              "bounded_one_large_prime": bounded}
    if result["pilot_results"]["one_large_prime"] != {
        "raw_rows": 23596, "unique_rows": 18440, "overlap_prior": 44,
        "new_rows": 18396, "unique_physical_rows": 44902,
        "above_base_quadratic_ideals": 67852,
        "singleton_above_base_quadratic_ideals": 66944,
        "residual_full_divisor_rows": 0, "noninvertible_singletons": 0,
    } or result["pilot_results"]["two_large_primes"] != {
        "raw_rows": 6126, "unique_rows": 6114, "overlap_prior": 28,
        "new_rows": 6086, "unique_physical_rows": 32592,
        "above_base_quadratic_ideals": 61498,
        "singleton_above_base_quadratic_ideals": 60616,
        "residual_full_divisor_rows": 0, "noninvertible_singletons": 0,
    } or result["all_archives"] != {
        "unique_physical_rows": 50648,
        "above_base_quadratic_ideals": 79140,
        "singleton_above_base_quadratic_ideals": 78036,
        "residual_full_divisor_rows": 0, "noninvertible_singletons": 0,
    }:
        raise ValueError(f"archived divisor result changed: {result}")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
