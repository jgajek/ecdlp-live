"""Audit nine complete signed Char3-163 CPU solves of one official target."""

import argparse
import hashlib
import json
import statistics
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
DATA = Path(__file__).resolve().parent
CONTROL = ROOT / "docs/benchmarks/char3-parallel-2026-12-26/live-char3-163.json"
CONTROL_97 = ROOT / "docs/benchmarks/char3-parallel-2026-12-26/live-char3-97.json"
BINARY_SHA256 = "27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343"
SEQUENCE = [16, 24, 32, 32, 24, 16, 24, 16, 32]
REHEARSALS = {
    "char3-163": (32, 15158, "c7bcae04bda39a6badfd28abdc477bb2b22ae4188b6a3226057314ce5b43ea0e"),
    "char3-97": (16, 3644, "24051a5b02531383911cbb3c9beb53b8301ae167e4e2c7c635669c6924f723b6"),
}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    control = json.loads(CONTROL.read_text(encoding="utf-8-sig"))
    report = json.loads((DATA / "results.json").read_text(encoding="utf-8-sig"))
    raw_runs = json.loads((DATA / "raw-results.json").read_text(encoding="utf-8-sig"))
    assert report["schema"] == "ecdlp-participant/char3-163-thread-sweep/v1"
    assert report["curve"] == "char3-163" and report["round"] == 35146612
    assert report["date"] == "2026-12-26" and report["handle"] == "jgajek"
    assert report["binary_sha256"] == BINARY_SHA256
    runs = report["runs"]
    assert [run["threads"] for run in runs] == SEQUENCE
    assert [{key: value for key, value in run.items() if key != "proof"} for run in runs] == raw_runs
    groups = {16: [], 24: [], 32: []}
    for index, run in enumerate(runs, start=1):
        name = f"trial-{index:02}-t{run['threads']}"
        assert run["name"] == name
        assert run["proof"] == f"{name}.json"
        path = DATA / run["proof"]
        raw = path.read_bytes()
        proof = json.loads(raw)
        assert hashlib.sha256(raw).hexdigest() == run["proof_sha256"]
        assert run["binary_sha256"] == BINARY_SHA256
        assert run["date"] == "2026-12-26" and run["round"] == 35146612
        assert proof["curve_id"] == "char3-163" and proof["handle"] == "jgajek"
        for key in ("beacon", "public_key_compressed", "message", "signature_hex", "engine_revision"):
            assert proof[key] == control[key], (name, key)
        assert proof["threads"] == run["threads"]
        assert proof["compute_ms"] == run["compute_ms"]
        assert run["process_wall_ms"] >= run["compute_ms"]
        subprocess.run([str(args.binary), "verify", str(path)], check=True, capture_output=True)
        groups[run["threads"]].append(run["compute_ms"])
    for threads, times in groups.items():
        print(f"{threads} threads: {times}; median {statistics.median(times)} ms")
    controls = {"char3-163": control, "char3-97": json.loads(CONTROL_97.read_text(encoding="utf-8-sig"))}
    for curve, (threads, compute_ms, digest) in REHEARSALS.items():
        path = DATA / f"rehearsal-{curve}.json"
        raw = path.read_bytes()
        proof = json.loads(raw)
        assert hashlib.sha256(raw).hexdigest() == digest
        assert proof["curve_id"] == curve and proof["handle"] == "jgajek"
        assert proof["threads"] == threads and proof["compute_ms"] == compute_ms
        for key in ("beacon", "public_key_compressed", "message", "signature_hex", "engine_revision"):
            assert proof[key] == controls[curve][key], (curve, key)
        subprocess.run([str(args.binary), "verify", str(path)], check=True, capture_output=True)
    print("Nine sweep and two sprint-rehearsal signed proofs verified")


if __name__ == "__main__":
    main()
