"""Independently audit every extracted special-q child with exact arithmetic."""

import argparse
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "scripts"))
from audit_relations import audit  # noqa: E402


def check(child):
    result = audit(child)
    if not result["valid"] or result["complete_nfs_logarithm_system"]:
        raise ValueError(f"invalid child result: {child}")
    return result["rows"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("batch", type=Path)
    parser.add_argument("--jobs", type=int, required=True)
    parser.add_argument("--rows", type=int, required=True)
    parser.add_argument("--workers", type=int, default=8)
    args = parser.parse_args()
    if not 1 <= args.jobs <= 4096 or args.rows < 0 or not 1 <= args.workers <= 32:
        parser.error("invalid audit budget")
    children = [args.batch / "jobs" / f"{index:06d}" for index in range(args.jobs)]
    if any(not child.is_dir() for child in children):
        raise ValueError("missing expected batch child")
    if len(list((args.batch / "jobs").iterdir())) != args.jobs:
        raise ValueError("unexpected additional batch child")
    with ProcessPoolExecutor(max_workers=args.workers) as pool:
        rows = sum(pool.map(check, children, chunksize=8))
    if rows != args.rows:
        raise ValueError(f"expected {args.rows} rows, audited {rows}")
    print(json.dumps({"audited_children": len(children), "verified_rows": rows}))


if __name__ == "__main__":
    main()
