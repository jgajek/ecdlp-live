"""Audit matched original-signed CUDA batch-four and release-kernel solves."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda-batch4-2026-12-17"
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
SIGNED_FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")
CANDIDATE_SHA256 = "840da5e35b8c0c6c8aec48707581da2f5c48d27795c21c7a0543636af144ab48"
BASELINE_SHA256 = "7d3c7ba9ce63e2f9fbcec314d76e54cf2f7e77319532da4bdbd8b10feb94f7fc"
SCRIPT_SHA256 = "923085710c5d5010447522c365fa27fe17a6a3547e602fc74b0584eb0dc00489"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def original(date: str, curve: str) -> dict:
    folder = f"record-sprint-{date}" if date == "2026-12-14" or curve == "ss-68" else f"daily-extra-{date}"
    path = ROOT / "docs/benchmarks" / folder / f"{curve}.json"
    return json.loads(path.read_text(encoding="utf-8"))


def check(binary: Path) -> dict:
    manifest = json.loads((EVIDENCE / "manifest.json").read_text(encoding="utf-8"))
    if (manifest["schema"] != "ecdlp-participant/actual-signed-cuda-batch4-comparison/v1" or
            manifest["candidate_sha256"] != CANDIDATE_SHA256 or
            manifest["baseline_sha256"] != BASELINE_SHA256 or
            len(manifest["proof_sha256"]) != len(CASES)):
        raise ValueError("batch-four evidence manifest differs from the guarded run")
    script = EVIDENCE / "run.ps1"
    if (manifest["script_sha256"] != SCRIPT_SHA256 or sha256(script) != SCRIPT_SHA256 or
            CANDIDATE_SHA256 not in script.read_text(encoding="utf-8") or
            BASELINE_SHA256 not in script.read_text(encoding="utf-8")):
        raise ValueError("guarded workstation script or executable hashes changed")
    task_log = (EVIDENCE / "task.log").read_text(encoding="utf-8")
    if ("PASS cuda-check" not in task_log or
            "Comparison complete; completed=8/8 failures=0" not in task_log or
            "PASS every baseline/candidate pair" not in task_log):
        raise ValueError("workstation comparison did not finish and cross-check every pair")
    rows = [json.loads(line) for line in (EVIDENCE / "results.jsonl").read_text(
        encoding="utf-8-sig"
    ).splitlines()]
    if len(rows) != len(CASES):
        raise ValueError("expected eight complete signed solve rows")

    pairs = {}
    for row, (date, curve, variant) in zip(rows, CASES, strict=True):
        name = f"{date}-{curve}-{variant}"
        if (row["date"], row["curve"], row["variant"], row["exit_code"],
                row["verified"], row["timed_out"]) != (date, curve, variant, 0, True, False):
            raise ValueError(f"{name}: failed, timed-out or reordered case")
        if (PureWindowsPath(row["proof"]).name != f"{name}.proof.json" or
                PureWindowsPath(row["stderr"]).name != f"{name}.stderr.log"):
            raise ValueError(f"{name}: output path differs from guarded run")
        proof_path = EVIDENCE / f"{name}.proof.json"
        if sha256(proof_path) != manifest["proof_sha256"].get(proof_path.name):
            raise ValueError(f"{name}: proof hash changed")
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        accepted = original(date, curve)
        if any(proof[field] != accepted[field] for field in SIGNED_FIELDS):
            raise ValueError(f"{name}: signed target differs from the accepted original")
        round_number = 34801012 if date == "2026-12-14" else 34829812
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"],
                proof["threads"]) != (curve, "jgajek", round_number, 131072):
            raise ValueError(f"{name}: proof metadata changed")
        output = (EVIDENCE / f"{name}.stdout.log").read_text(encoding="utf-8")
        measured = re.search(r"\(([0-9.]+)s, ([0-9.]+) M ops/s\)", output)
        if not measured:
            raise ValueError(f"{name}: solver output missing")
        seconds = proof["compute_ms"] / 1000
        if seconds <= 0:
            raise ValueError(f"{name}: nonpositive solver time")
        rate = proof["total_ops"] / seconds / 1e6
        if (row["wall_seconds"] + 0.05 < seconds or
                abs(seconds - float(measured.group(1))) > 0.001 or
                abs(rate - float(measured.group(2))) > 0.02):
            raise ValueError(f"{name}: proof, process and solver timings disagree")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(proof_path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{name}: native verification failed: {verified.stderr}")
        pairs.setdefault((date, curve), {})[variant] = {
            "wall_seconds": row["wall_seconds"],
            "compute_seconds": seconds,
            "ops_per_second": rate * 1e6,
            "search_ops": proof["total_ops"],
            "background_bn_pid": row["background_bn_pid"],
        }
    if len(pairs) != 4 or any(set(pair) != {"baseline", "candidate"} for pair in pairs.values()):
        raise ValueError("missing matched baseline/candidate pair")
    return {
        f"{date}/{curve}": {
            "baseline": pair["baseline"],
            "candidate": pair["candidate"],
            "same_background_bn_pid": (
                pair["baseline"]["background_bn_pid"] == pair["candidate"]["background_bn_pid"]
            ),
            "candidate_rate_change_percent": 100 * (
                pair["candidate"]["ops_per_second"] / pair["baseline"]["ops_per_second"] - 1
            ),
        }
        for (date, curve), pair in pairs.items()
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    result = check(parser.parse_args().binary)
    print(json.dumps(result, indent=2, sort_keys=True))
