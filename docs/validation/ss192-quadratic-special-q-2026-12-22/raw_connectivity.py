"""Exploratory SS-192 auxiliary-ideal incidence after mathematical journal audits.

This omits Frobenius folding, unit corrections and equation normalization.
The 2-core is not a certified log-rank or unit-class result.
"""

import json
import sys
from collections import Counter, defaultdict, deque
from pathlib import Path


def rows(directory):
    with (directory / "relations.bin").open("rb") as stream:
        stream.read(40)
        while size := stream.read(4):
            frame = json.loads(stream.read(int.from_bytes(size, "little")))
            stream.read(32)
            yield from frame["rows"]


def jobs(directory):
    return sorted((directory / "jobs").iterdir())


def stats(directories):
    by_position = {}
    duplicates = 0
    for directory in directories:
        for row in rows(directory):
            key = (row["a"], row["b"])
            value = {name: item for name, item in row.items() if name != "index"}
            if key in by_position:
                if by_position[key] != value:
                    raise ValueError(f"conflicting physical row: {key}")
                duplicates += 1
            else:
                by_position[key] = value
    auxiliary = [
        {(side, power["prime"], power["root"])
         for side, powers in enumerate(row["powers"])
         for power in powers if power["prime"] > 100_000}
        for row in by_position.values()
    ]
    frequency = Counter(key for row in auxiliary for key in row)
    incident = defaultdict(list)
    for index, row in enumerate(auxiliary):
        for key in row:
            incident[key].append(index)
    removed = [False] * len(auxiliary)
    pending = deque(index for index, row in enumerate(auxiliary)
                    if any(frequency[key] == 1 for key in row))
    while pending:
        index = pending.popleft()
        if removed[index] or not any(frequency[key] == 1 for key in auxiliary[index]):
            continue
        removed[index] = True
        for key in auxiliary[index]:
            frequency[key] -= 1
            if frequency[key] == 1:
                pending.extend(i for i in incident[key] if not removed[i])
    return {
        "unique_rows": len(auxiliary),
        "duplicate_physical_rows": duplicates,
        "above_base_ideal_counts": dict(sorted(Counter(map(len, auxiliary)).items())),
        "distinct_above_base_ideals": len(incident),
        "repeated_above_base_ideals": sum(len(positions) > 1 for positions in incident.values()),
        "raw_auxiliary_2_core_rows": len(auxiliary) - sum(removed),
    }


if __name__ == "__main__":
    root = Path(sys.argv[1])
    grid = Path(sys.argv[2])
    two = jobs(root / "selected-unit-qbatch256-r512-fit-lp10b")
    three = jobs(root / "selected-unit-qbatch256-r512-fit-lp3")
    frontier = jobs(root / "selected-unit-frontier-q1-batch")
    for label, directories in (
        ("two_large_primes", two),
        ("frontier", frontier),
        ("three_large_primes", three),
        ("grid_plus_two", [grid, *two]),
        ("grid_plus_two_plus_frontier", [grid, *two, *frontier]),
        ("grid_plus_three", [grid, *three]),
    ):
        print(label, json.dumps(stats(directories), sort_keys=True))
