"""Prove whether the archived SS-192 unit rows can contain a divisor dependency.

The archives were mathematically audited separately. This check binds their exact
bytes, verifies journal frame checksums, and peels columns of the *full* quadratic
divisor matrix modulo the declared SS-192 subgroup order. A zero residual core
proves that these rows cannot make a nonzero unit-class word.
"""

import hashlib
import io
import json
import math
import zipfile
from collections import defaultdict, deque
from pathlib import Path


HERE = Path(__file__).resolve().parent
ARCHIVES = (
    (HERE.parent / "ss192-units-2026-12-22" / "selected-units-grid4096-lp100m.zip",
     "7090e5371d89efa5227af4a2d52a79cc28a1b24f4884f3a56a8e8a718afac5db"),
    (HERE / "selected-unit-qbatch256-r512-fit-lp10b.zip",
     "bc5eb97e04942108ffc259b8f34ffb6bfbc4563eb07fa2d06698b98cf7dd1e80"),
    (HERE / "selected-unit-frontier-q1-batch.zip",
     "51171ed9e9aec7b9a74e8db85ff1410dcc97dc68cb0413f2532cd8e5689b2dd0"),
    (HERE / "selected-unit-qbatch256-r512-fit-lp3.zip",
     "787a6d9d93a48406b267ceabcc6439be7e00351fb93478d5f3673cdf777140f5"),
    (HERE / "selected-unit-repeated-frontier-q2-fg.zip",
     "c3736073bbc5b3f82e49bd5733919d82dbab23916318c67aa2187a9d236ec456"),
)
# ecdlp-core's SS-192 generator order, pinned by the audited curve specification.
ORDER = int("2944162f34d0583f16095f2ec2875b2a9445d4493a7ec41b", 16)


def archive_rows(path, expected_digest):
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != expected_digest:
        raise ValueError(f"archive digest mismatch: {path}")
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        # The older Windows-created archive stores backslashes in ZIP member
        # names. zipfile normalizes them on Windows, but leaves them intact on
        # Linux, so match the member basename with either separator.
        names = [name for name in archive.namelist()
                 if name.replace("\\", "/").rsplit("/", 1)[-1] == "relations.bin"]
        if not names:
            raise ValueError(f"archive contains no journals: {path}")
        for name in names:
            stream = io.BytesIO(archive.read(name))
            header = stream.read(40)
            if len(header) != 40 or header[:8] != b"ECDREL01":
                raise ValueError(f"invalid journal header: {name}")
            identity = header[8:]
            while size := stream.read(4):
                if len(size) != 4:
                    raise ValueError(f"torn frame length: {name}")
                length = int.from_bytes(size, "little")
                if not 0 < length <= 8 * 1024 * 1024:
                    raise ValueError(f"invalid frame length: {name}")
                payload, digest = stream.read(length), stream.read(32)
                if (len(payload) != length or len(digest) != 32 or
                        hashlib.sha256(identity + size + payload).digest() != digest):
                    raise ValueError(f"invalid frame checksum: {name}")
                yield from json.loads(payload)["rows"]


def full_divisor_core():
    positions = {}
    duplicates = 0
    for path, digest in ARCHIVES:
        for row in archive_rows(path, digest):
            position = row["a"], row["b"]
            value = {key: item for key, item in row.items() if key != "index"}
            if position in positions:
                if positions[position] != value:
                    raise ValueError(f"conflicting physical relation: {position}")
                duplicates += 1
            else:
                positions[position] = value

    divisors = []
    incident = defaultdict(set)
    for index, row in enumerate(positions.values()):
        # The verified quadratic divisor of a primitive row contains J^-1.
        divisor = {(0, 0): -1}
        for power in row["powers"][1]:
            key = power["prime"], power["root"]
            divisor[key] = divisor.get(key, 0) + power["exponent"]
        divisor = {key: exponent for key, exponent in divisor.items() if exponent}
        divisors.append(divisor)
        for key in divisor:
            incident[key].add(index)

    # The above-base frontier is the practical obstacle to obtaining a
    # dependency: an ideal appearing in only one row forces that row to zero.
    above_base = {key: rows for key, rows in incident.items() if key[0] > 100000}
    singleton_above_base = {key for key, rows in above_base.items() if len(rows) == 1}
    rows_with_two_singletons = sum(
        sum(key in singleton_above_base for key in divisor) >= 2
        for divisor in divisors
    )

    active = set(range(len(divisors)))
    pending = deque(key for key, rows in incident.items() if len(rows) == 1)
    nonunit_singletons = 0
    while pending:
        key = pending.popleft()
        if len(incident[key]) != 1:
            continue
        index = next(iter(incident[key]))
        if index not in active:
            continue
        if math.gcd(abs(divisors[index][key]), ORDER) != 1:
            nonunit_singletons += 1
            continue
        active.remove(index)
        for column in divisors[index]:
            incident[column].remove(index)
            if len(incident[column]) == 1:
                pending.append(column)

    result = {
        "unique_physical_rows": len(divisors),
        "duplicate_physical_rows": duplicates,
        "rows_eliminated_by_invertible_singletons": len(divisors) - len(active),
        "residual_full_divisor_rows": len(active),
        "noninvertible_singletons": nonunit_singletons,
        "above_base_quadratic_ideals": len(above_base),
        "singleton_above_base_quadratic_ideals": len(singleton_above_base),
        "rows_with_two_or_more_singleton_above_base_ideals": rows_with_two_singletons,
        "max_absolute_divisor_exponent": max(abs(exponent)
                                             for divisor in divisors
                                             for exponent in divisor.values()),
    }
    if result != {
        "unique_physical_rows": 26506,
        "duplicate_physical_rows": 1654,
        "rows_eliminated_by_invertible_singletons": 26506,
        "residual_full_divisor_rows": 0,
        "noninvertible_singletons": 0,
        "above_base_quadratic_ideals": 49840,
        "singleton_above_base_quadratic_ideals": 49122,
        "rows_with_two_or_more_singleton_above_base_ideals": 22784,
        "max_absolute_divisor_exponent": 5,
    }:
        raise ValueError(f"archived divisor result changed: {result}")
    return result


if __name__ == "__main__":
    print(json.dumps(full_divisor_core(), sort_keys=True))
