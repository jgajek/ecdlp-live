"""Audit two paired 8-solve RTX 4090 CUDA batch-size comparisons."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda-batch16-2026-12-16"
FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")
CASES = (
    ("2026-12-14", "ecdlp-64", "baseline"),
    ("2026-12-14", "ecdlp-64", "candidate"),
    ("2026-12-15", "ecdlp-64", "candidate"),
    ("2026-12-15", "ecdlp-64", "baseline"),
    ("2026-12-14", "ss-68", "candidate"),
    ("2026-12-14", "ss-68", "baseline"),
    ("2026-12-15", "ss-68", "baseline"),
    ("2026-12-15", "ss-68", "candidate"),
)


def original(date: str, curve: str) -> dict:
    folder = (f"record-sprint-{date}" if date == "2026-12-14" or curve == "ss-68"
              else f"daily-extra-{date}")
    return json.loads((ROOT / "docs/benchmarks" / folder / f"{curve}.json").read_text(
        encoding="utf-8"
    ))


def check(binary: Path) -> None:
    manifest = json.loads((EVIDENCE / "manifest.json").read_text(encoding="utf-8"))
    if len(manifest["proof_sha256"]) != 16:
        raise ValueError("expected sixteen archived signed proofs")
    script = (EVIDENCE / "run-first.ps1").read_text(encoding="utf-8")
    if manifest["candidate_sha256"] not in script or manifest["baseline_sha256"] not in script:
        raise ValueError("archived executable hashes differ from run script")
    check_log = (EVIDENCE / "hardware-check.log").read_text(encoding="utf-8")
    if "PASS cuda-check" not in check_log or manifest["candidate_sha256"] not in check_log:
        raise ValueError("RTX hardware check did not pass")
    rates: dict[tuple[str, str, str], dict[str, float]] = {}
    for series, task_name in (("first", "first-task.log"),
                              ("warm-repeat", "warm-repeat-task.log")):
        rows = [json.loads(line) for line in (EVIDENCE / series / "results.jsonl").read_text(
            encoding="utf-8"
        ).splitlines()]
        if len(rows) != len(CASES) or "Comparison complete; completed=8/8 failures=0" not in (
            EVIDENCE / task_name
        ).read_text(encoding="utf-8"):
            raise ValueError(f"{series}: comparison did not complete")
        for row, (date, curve, variant) in zip(rows, CASES, strict=True):
            name = f"{date}-{curve}-{variant}"
            if (row["date"], row["curve"], row["variant"], row["exit_code"],
                    row["verified"], row["timed_out"]) != (
                    date, curve, variant, 0, True, False
            ) or PureWindowsPath(row["proof"]).name != f"{name}.proof.json":
                raise ValueError(f"{series}/{name}: case identity changed")
            path = EVIDENCE / series / f"{name}.proof.json"
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            if manifest["proof_sha256"].get(f"{series}/{path.name}") != digest:
                raise ValueError(f"{series}/{name}: proof hash changed")
            proof = json.loads(path.read_text(encoding="utf-8"))
            accepted = original(date, curve)
            if any(proof[field] != accepted[field] for field in FIELDS):
                raise ValueError(f"{series}/{name}: signed target differs from site proof")
            if (proof["curve_id"], proof["handle"], proof["beacon"]["round"],
                    proof["threads"]) != (
                    curve, "jgajek", 34801012 if date == "2026-12-14" else 34829812,
                    131072
            ):
                raise ValueError(f"{series}/{name}: proof metadata changed")
            output = (EVIDENCE / series / f"{name}.stdout.log").read_text(encoding="utf-8")
            measured = re.search(r"\(([0-9.]+)s, ([0-9.]+) M ops/s\)", output)
            if not measured:
                raise ValueError(f"{series}/{name}: solve output missing")
            rate = proof["total_ops"] / (proof["compute_ms"] / 1000) / 1e6
            if abs(rate - float(measured.group(2))) > 0.02 or (
                abs(proof["compute_ms"] / 1000 - float(measured.group(1))) > 0.001
            ) or row["wall_seconds"] <= proof["compute_ms"] / 1000:
                raise ValueError(f"{series}/{name}: operation rate or clock mismatch")
            audit(proof)
            verified = subprocess.run(
                [str(binary), "verify", str(path)],
                capture_output=True, text=True, timeout=30, check=False,
            )
            if verified.returncode:
                raise ValueError(f"{series}/{name}: native verification failed: {verified.stderr}")
            rates[(series, date, curve)] = rates.get((series, date, curve), {}) | {variant: rate}
    slower = sum(pair["candidate"] < pair["baseline"] for pair in rates.values())
    if slower != 7:
        raise ValueError(f"documented throughput result changed: {slower}/8 slower")
    print("Sixteen signed CUDA solves passed; batch-16 throughput lower in 7/8 matched pairs")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
