"""Exploratory raw ideal-incidence counts after independent journal auditing.

This intentionally omits Frobenius folding, unit corrections and equation
normalization. Its 2-core count is not a certified logarithm rank.
"""

import json
import sys
from collections import Counter, defaultdict, deque
from pathlib import Path


def stats(directory: Path):
    counts = [set(), set()]
    large = [set(), set()]
    auxiliary_rows = []
    rows = no_above_base = 0
    with (directory / "relations.bin").open("rb") as stream:
        stream.read(40)
        while size := stream.read(4):
            length = int.from_bytes(size, "little")
            frame = json.loads(stream.read(length))
            stream.read(32)
            for row in frame["rows"]:
                rows += 1
                within_bound = True
                auxiliary = set()
                for side, powers in enumerate(row["powers"]):
                    for power in powers:
                        key = (power["prime"], power["root"])
                        if power["prime"] <= 100_000:
                            counts[side].add(key)
                        else:
                            large[side].add(key)
                            auxiliary.add((side, *key))
                            within_bound = False
                no_above_base += within_bound
                auxiliary_rows.append(auxiliary)
    frequency = Counter(key for row in auxiliary_rows for key in row)
    incident = defaultdict(list)
    for index, row in enumerate(auxiliary_rows):
        for key in row:
            incident[key].append(index)
    removed = [False] * rows
    pending = deque(index for index, row in enumerate(auxiliary_rows)
                    if any(frequency[key] == 1 for key in row))
    while pending:
        index = pending.popleft()
        if removed[index] or not any(frequency[key] == 1 for key in auxiliary_rows[index]):
            continue
        removed[index] = True
        for key in auxiliary_rows[index]:
            frequency[key] -= 1
            if frequency[key] == 1:
                pending.extend(j for j in incident[key] if not removed[j])
    return {
        "rows": rows,
        "rows_without_above_base_primes": no_above_base,
        "ordinary_ideals_seen": [len(x) for x in counts],
        "large_ideals_seen": [len(x) for x in large],
        "large_ideals_repeated": sum(len(positions) >= 2 for positions in incident.values()),
        "raw_auxiliary_2_core_rows": rows - sum(removed),
    }


root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent / "journals"
for directory in ("baseline-grid4096", "selected-grid4096", "selected-grid4096-lp100m"):
    print(directory, json.dumps(stats(root / directory)))
