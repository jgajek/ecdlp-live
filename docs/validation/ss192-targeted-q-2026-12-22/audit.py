"""Check the pinned SS-192 singleton-targeted special-q collection pilots.

This verifies source and pilot archive hashes, journal frames, deterministic q
selection, physical-row deduplication, and necessary divisor-core counts. The
separate relation auditor checks the mathematics of every saved row.
"""

import hashlib
import json
import runpy
import zipfile
from collections import Counter, defaultdict, deque
from pathlib import Path


HERE = Path(__file__).resolve().parent
OLDER = runpy.run_path(str(HERE.parent / "ss192-factor-base-q-2026-12-22" / "audit.py"))
PRIOR = OLDER["PRIOR"]
PILOTS = (
    ("r512", "targeted-q.zip", "c0db7d7db7be9a042ec5b0a37e5cfc487fe8b97182ee6f2cf71752438409e857", 49, 48),
    ("r1024", "targeted-q-r1024.zip", "7cb1cbc6ba14bbc15a14fb89d0938c0b039f5feead7b41281fd4c9b8ebba357e", 62, 59),
    ("root_r1024", "targeted-q-root-r1024.zip", "106e4a7e72ac6105fc677c576e1c6b09b314bc353b96bd1c5ce545ed95d0c75d", 60, 57),
)


def checked_json(name, digest):
    raw = (HERE / name).read_bytes()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError(f"changed input: {name}")
    return json.loads(raw)


def source_rows():
    rows, _ = OLDER["rows_from"](PRIOR.ARCHIVES)
    rows.update(OLDER["rows_from"]((OLDER["LARGE"],))[0])
    rows.update(OLDER["rows_from"]((OLDER["SMALL"],))[0])
    if len(rows) != 50648:
        raise ValueError("source relation count changed")
    return rows


def selected_q(rows):
    already_collected = set()
    for path, _ in PRIOR.ARCHIVES:
        with zipfile.ZipFile(path) as archive:
            plans = [name for name in archive.namelist()
                     if name.replace("\\", "/").endswith("/batch.json")]
            if plans:
                for ideal in json.loads(archive.read(plans[0]))["ideals"]:
                    already_collected.add((ideal["side"], ideal["prime"], ideal["root"]))
    occurrences = Counter()
    anchors = {}
    for position, row in rows.items():
        large = [(int(power["prime"]), int(power["root"]))
                 for power in row["powers"][1] if int(power["prime"]) > 100000]
        occurrences.update(set(large))
        if len(large) == 1 and large[0][0] <= 1000000:
            anchors.setdefault(large[0], position)
    eligible = sorted((prime, root, anchors[prime, root])
                      for prime, root in anchors
                      if occurrences[prime, root] == 1
                      and (1, prime, root) not in already_collected)
    chosen = []
    seen_primes = set()
    for prime, root, position in eligible:
        if prime not in seen_primes:
            chosen.append((prime, root, position))
            seen_primes.add(prime)
        if len(chosen) == 64:
            break
    if len(chosen) != 64:
        raise ValueError("insufficient anchored q ideals")
    ideals = checked_json(
        "q-ideals.json", "53272a28c3fbbfbfb2d25163315025eb4b12322da9e71714552dcb43960b3d01"
    )
    anchors_file = checked_json(
        "anchors.json", "78c931f50709ad82c131a5b730851091a96a6657f8ed0d0d84d8743297767c0a"
    )
    expected_ideals = {"schema": "ecdlp-participant/sieve-q-ideals/v1",
                       "ideals": [{"side": 1, "prime": p, "root": r} for p, r, _ in chosen]}
    expected_anchors = [{"prime": p, "root": r, "anchor_a": pos[0], "anchor_b": pos[1]}
                        for p, r, pos in chosen]
    if ideals != expected_ideals or anchors_file != expected_anchors:
        raise ValueError("q list no longer matches independently replayed source rows")
    return chosen


def large_prime_core(rows):
    divisors = []
    incident = defaultdict(set)
    for index, row in enumerate(rows.values()):
        columns = {(int(power["prime"]), int(power["root"]))
                   for power in row["powers"][1] if int(power["prime"]) > 100000}
        divisors.append(columns)
        for column in columns:
            incident[column].add(index)
    active = set(range(len(divisors)))
    pending = deque(column for column, uses in incident.items() if len(uses) == 1)
    while pending:
        column = pending.popleft()
        if len(incident[column]) != 1:
            continue
        index = next(iter(incident[column]))
        if index not in active:
            continue
        active.remove(index)
        for other in divisors[index]:
            incident[other].remove(index)
            if len(incident[other]) == 1:
                pending.append(other)
    return len(active)


def main():
    prior = source_rows()
    chosen = selected_q(prior)
    selected = {(p, r) for p, r, _ in chosen}
    if large_prime_core(prior) != 240 or OLDER["divisor_result"](prior)["residual_full_divisor_rows"] != 0:
        raise ValueError("source divisor core changed")
    observed = {}
    for label, name, digest, expected_rows, expected_overlap in PILOTS:
        path = HERE / name
        fresh, raw = OLDER["rows_from"](((path, digest),))
        overlap = sum(position in prior for position in fresh)
        if (raw, len(fresh), overlap) != (expected_rows, expected_rows, expected_overlap):
            raise ValueError(f"changed pilot row counts: {label}")
        with zipfile.ZipFile(path) as archive:
            plan = json.loads(archive.read(next(
                n for n in archive.namelist()
                if n.replace("\\", "/").endswith("/batch.json")
            )))
        if (len(plan["ideals"]) != 64 or plan["physical_bound"] != 1000000
                or not plan["share_base"] or plan["template"]["large_primes"] !=
                {"bound": 10000000000, "max_per_side": 1, "cofactor_work": 100000}
                or [(v["prime"], v["root"]) for v in plan["ideals"]] !=
                [(p, r) for p, r, _ in chosen]):
            raise ValueError(f"changed pilot selection or policy: {label}")
        radius = 512 if label == "r512" else 1024
        if (plan["template"]["radius"] != radius or plan["template"]["b_max"] != radius
                or bool(plan["template"].get("quadratic_root")) != label.startswith("root")):
            raise ValueError(f"changed pilot geometry: {label}")
        for position, row in fresh.items():
            if position not in prior:
                large = [(int(power["prime"]), int(power["root"]))
                         for power in row["powers"][1] if int(power["prime"]) > 100000]
                if len(large) != 1 or large[0] not in selected:
                    raise ValueError(f"new row has an unexpected large-prime divisor: {position}")
        combined = dict(prior)
        combined.update(fresh)
        observed[label] = {"rows": raw, "overlap_prior": overlap,
                           "new_rows": len(fresh) - overlap,
                           "large_prime_core": large_prime_core(combined),
                           "full_divisor_core": OLDER["divisor_result"](combined)["residual_full_divisor_rows"]}
    if observed != {
        "r512": {"rows": 49, "overlap_prior": 48, "new_rows": 1,
                 "large_prime_core": 242, "full_divisor_core": 0},
        "r1024": {"rows": 62, "overlap_prior": 59, "new_rows": 3,
                  "large_prime_core": 246, "full_divisor_core": 0},
        "root_r1024": {"rows": 60, "overlap_prior": 57, "new_rows": 3,
                       "large_prime_core": 246, "full_divisor_core": 0},
    }:
        raise ValueError(f"pilot connectivity changed: {observed}")
    print(json.dumps({"chosen_q": len(chosen), "prior_rows": len(prior), "pilots": observed},
                     sort_keys=True))


if __name__ == "__main__":
    main()
