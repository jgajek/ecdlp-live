"""Audit complete signed Char3-163 single-solver and two-solver races."""

import argparse
import hashlib
import json
import statistics
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
DATA = Path(__file__).resolve().parent
CONTROL = ROOT / "docs/benchmarks/char3-parallel-2026-12-26/live-char3-163.json"
SEQUENCE = ["single32", "race16", "race16", "single32", "single32", "race16"]
BINARY_SHA256 = "27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    report = json.loads((DATA / "results.json").read_text(encoding="utf-8-sig"))
    raw = json.loads((DATA / "raw-results.json").read_text(encoding="utf-8-sig"))
    control = json.loads(CONTROL.read_text(encoding="utf-8-sig"))
    assert report["schema"] == "ecdlp-participant/char3-163-race/v1"
    assert report["curve"] == "char3-163" and report["round"] == 35146612
    assert report["date"] == "2026-12-26" and report["handle"] == "jgajek"
    assert report["binary_sha256"] == BINARY_SHA256
    assert [row["mode"] for row in raw] == SEQUENCE
    assert len(report["runs"]) == 9
    expected = []
    first_ready = {"single32": [], "race16": []}
    for index, row in enumerate(raw, start=1):
        mode = SEQUENCE[index - 1]
        assert row["name"] == f"trial-{index:02}-{mode}"
        assert row["binary_sha256"] == BINARY_SHA256
        assert row["round"] == 35146612 and row["date"] == "2026-12-26"
        assert row["threads_per_solver"] == (32 if mode == "single32" else 16)
        assert len(row["proofs"]) == (1 if mode == "single32" else 2)
        assert row["first_ready_wall_ms"] == min(p["ready_wall_ms"] for p in row["proofs"])
        first_ready[mode].append(row["first_ready_wall_ms"])
        for solver, item in enumerate(row["proofs"], start=1):
            assert item["file"] == f"proof-{solver}.json"
            name = f"{row['name']}-{item['file']}"
            expected.append({
                "trial": row["name"], "mode": mode, "curve": "char3-163",
                "round": 35146612, "threads": row["threads_per_solver"],
                "first_ready_wall_ms": row["first_ready_wall_ms"],
                "proof": name, "proof_sha256": item["proof_sha256"],
                "compute_ms": item["compute_ms"], "ready_wall_ms": item["ready_wall_ms"],
            })
            path = DATA / name
            data = path.read_bytes()
            assert hashlib.sha256(data).hexdigest() == item["proof_sha256"]
            proof = json.loads(data)
            assert proof["curve_id"] == "char3-163" and proof["handle"] == "jgajek"
            assert proof["threads"] == row["threads_per_solver"]
            assert proof["compute_ms"] == item["compute_ms"]
            assert item["ready_wall_ms"] >= proof["compute_ms"]
            for key in ("beacon", "public_key_compressed", "message", "signature_hex", "engine_revision"):
                assert proof[key] == control[key], (name, key)
            subprocess.run([str(args.binary), "verify", str(path)], check=True, capture_output=True)
    assert report["runs"] == expected
    for mode in ("single32", "race16"):
        times = first_ready[mode]
        print(f"{mode}: first-ready wall {times}; median {statistics.median(times)} ms")
    print("Nine complete original signed Char3-163 proofs verified")


if __name__ == "__main__":
    main()
