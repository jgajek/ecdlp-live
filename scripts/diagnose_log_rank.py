"""Exact, bounded rank diagnostic for a verified NFS logarithm system.

This is an offline research diagnostic, not a rank certificate or curve solve.
First run `ecdlp sieve verify-log-system` and the independent log-system audit.
"""

import argparse
import json
from pathlib import Path
import time


def polynomial(context):
    witness = context["unit_maps"]
    if witness["schema"] == "ecdlp-participant/sieve-unit-class/v1":
        polynomial = witness["source"]["manifest"]["factor_base"]["polynomial"]
    elif witness["schema"] == "ecdlp-participant/sieve-unit-maps/v1":
        polynomial = witness["polynomial"]
    else:
        raise ValueError("unknown unit-witness schema")
    return polynomial


def reduced_row(terms, selected, p):
    row = {}
    for column, coefficient in terms:
        if column not in selected:
            continue
        value = int(coefficient, 16) if isinstance(coefficient, str) else coefficient
        value = (row.get(column, 0) + value) % p
        if value:
            row[column] = value
        else:
            row.pop(column, None)
    return row


def pivot_order(rows, selected):
    frequency = {column: 0 for column in selected}
    for terms in rows:
        for column, _ in terms:
            if column in frequency:
                frequency[column] += 1
    return {
        column: priority
        for priority, column in enumerate(sorted(selected, key=lambda c: (frequency[c], c)))
    }


def row_rank(rows, selected, p, max_entries, order=None, deadline=None):
    if not selected:
        return 0, 0
    if order is None:
        order = {column: column for column in selected}
    pivots = {}
    peak_entries = 0
    for terms in rows:
        if deadline is not None and time.monotonic() >= deadline:
            raise TimeoutError("rank diagnostic time budget expired")
        row = reduced_row(terms, selected, p)
        while row:
            if deadline is not None and time.monotonic() >= deadline:
                raise TimeoutError("rank diagnostic time budget expired")
            lead = min(row, key=order.__getitem__)
            existing = pivots.get(lead)
            if existing is None:
                inv = pow(row[lead], -1, p)
                pivot = {k: v * inv % p for k, v in row.items()}
                pivots[lead] = pivot
                peak_entries += len(pivot)
                if peak_entries > max_entries:
                    raise ValueError("pivot-entry budget exceeded; rerun with a larger budget")
                if len(pivots) == len(selected):
                    return len(pivots), peak_entries
                break
            factor = row[lead]
            for col, value in existing.items():
                updated = (row.get(col, 0) - factor * value) % p
                if updated:
                    row[col] = updated
                else:
                    row.pop(col, None)
    return len(pivots), peak_entries


def analyze(system, context, core_bound, max_rows, max_entries,
            target_columns=None, seconds=60, upper_bound_only=False):
    deadline = time.monotonic() + seconds
    if system["schema"] not in (
        "ecdlp-participant/sieve-linear-system/v1",
        "ecdlp-participant/sieve-linear-system/v2",
    ):
        raise ValueError("unknown linear-system schema")
    columns = context["columns"]
    if system["columns"] != len(columns):
        raise ValueError("system/context column mismatch")
    params = polynomial(context)
    if system["curve"] != params["curve"]:
        raise ValueError("system/context curve mismatch")
    p = int(params["subgroup_order"], 16)
    if p < 3 or p % 2 == 0:
        raise ValueError("invalid subgroup modulus")
    selected_rows = system["rows"][:max_rows]
    full = set(range(len(columns)))
    auxiliary = {
        i
        for i, column in enumerate(columns)
        if column["kind"] == "ideal" and int(column["prime"]) > core_bound
    }
    if target_columns is not None and target_columns < len(full) - len(auxiliary):
        raise ValueError("target column count is below observed protected columns")
    if upper_bound_only:
        auxiliary_rank, auxiliary_entries = row_rank(
            selected_rows, auxiliary, p, max_entries,
            pivot_order(selected_rows, auxiliary), deadline
        )
        protected_upper_bound = min(
            len(full) - len(auxiliary), len(selected_rows) - auxiliary_rank
        )
        result = {
            "curve": system["curve"],
            "rows_analyzed": len(selected_rows),
            "rows_total": len(system["rows"]),
            "columns": len(columns),
            "observed_protected_columns": len(full) - len(auxiliary),
            "auxiliary_columns": len(auxiliary),
            "auxiliary_rank": auxiliary_rank,
            "independent_protected_constraints_upper_bound": protected_upper_bound,
            "auxiliary_pivot_entries": auxiliary_entries,
            "complete_input": len(selected_rows) == len(system["rows"]),
        }
        if target_columns is not None:
            result["target_columns"] = target_columns
            result["analyzed_target_columns_deficit_lower_bound"] = max(
                0, target_columns - protected_upper_bound
            )
        return result
    full_rank, full_entries = row_rank(
        selected_rows, full, p, max_entries, pivot_order(selected_rows, full), deadline
    )
    auxiliary_rank, auxiliary_entries = row_rank(
        selected_rows, auxiliary, p, max_entries,
        pivot_order(selected_rows, auxiliary), deadline
    )
    protected_rank = full_rank - auxiliary_rank
    result = {
        "curve": system["curve"],
        "rows_analyzed": len(selected_rows),
        "rows_total": len(system["rows"]),
        "columns": len(columns),
        "observed_protected_columns": len(full) - len(auxiliary),
        "auxiliary_columns": len(auxiliary),
        "row_rank": full_rank,
        "auxiliary_rank": auxiliary_rank,
        "independent_protected_constraints": protected_rank,
        "unresolved_observed_protected_columns": len(full) - len(auxiliary) - protected_rank,
        "pivot_entries": {"full": full_entries, "auxiliary": auxiliary_entries},
        "complete_input": len(selected_rows) == len(system["rows"]),
    }
    if target_columns is not None:
        result["target_columns"] = target_columns
        result["target_columns_minus_analyzed_rank"] = target_columns - protected_rank
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--core-bound", type=int, default=100_000)
    parser.add_argument("--max-rows", type=int, default=2_000)
    parser.add_argument("--max-entries", type=int, default=2_000_000)
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument(
        "--upper-bound-only", action="store_true",
        help="Compute a rigorous protected-rank upper bound from exact auxiliary rank and row count",
    )
    parser.add_argument(
        "--target-columns",
        type=int,
        help="independently established complete protected-base column count",
    )
    args = parser.parse_args()
    if (args.core_bound < 2 or args.max_rows < 1 or args.max_entries < 1
            or args.seconds < 1
            or args.target_columns is not None and args.target_columns < 1):
        parser.error("bounds must be positive")
    with (args.directory / "system.json").open() as stream:
        system = json.load(stream)
    with (args.directory / "log-context.json").open() as stream:
        context = json.load(stream)
    print(json.dumps(analyze(system, context, args.core_bound, args.max_rows,
                             args.max_entries, args.target_columns, args.seconds,
                             args.upper_bound_only), indent=2))


if __name__ == "__main__":
    main()
