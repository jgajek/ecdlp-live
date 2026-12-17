"""Audit four original-signed RTX 4090 warp/legacy CUDA solves."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda-warp-2026-12-17"
CASES = (("2026-12-14", "baseline"), ("2026-12-14", "candidate"),
         ("2026-12-15", "candidate"), ("2026-12-15", "baseline"))
SIGNED_FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")
BASELINE_SHA256 = "c9b0ca85ef40e4612483bdba3a9e7b153d0cba6a328104f4f1635f375d3e4373"
CANDIDATE_SHA256 = "3812a6168b15f781ccf5a1368ece0f0e90919460a39aecdb54bd6796a6b8d315"
SCRIPT_SHA256 = "47db5628106338a170eabcccdac89885dff82ff10e66ac58a5f9fffcea80e671"
PATCH_SHA256 = "35a4014712b068222cbe15261770da40b3d1e4c0ebc0003ae08828adcc7e0681"


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check(binary: Path) -> dict:
    manifest = json.loads((EVIDENCE / "manifest.json").read_text(encoding="utf-8"))
    if (manifest["schema"] != "ecdlp-participant/actual-signed-cuda-warp-comparison/v1"
            or manifest["baseline_sha256"] != BASELINE_SHA256
            or manifest["candidate_sha256"] != CANDIDATE_SHA256
            or manifest["script_sha256"] != SCRIPT_SHA256
            or digest(EVIDENCE / "run.ps1") != SCRIPT_SHA256
            or manifest["candidate_base_commit"] != "142bfa246defd9d593514cbdfa8dcd3d294df5db"
            or manifest["candidate_commit"] != "0f46251badba8db5f9ea53393236e2bd757dc038"
            or manifest["candidate_patch_sha256"] != PATCH_SHA256
            or digest(EVIDENCE / "candidate.patch") != PATCH_SHA256
            or len(manifest["proof_sha256"]) != len(CASES)):
        raise ValueError("warp evidence manifest or guarded script changed")
    script = (EVIDENCE / "run.ps1").read_text(encoding="utf-8")
    if BASELINE_SHA256 not in script or CANDIDATE_SHA256 not in script:
        raise ValueError("guarded script does not pin both executables")
    check_out = EVIDENCE / "cuda-check.stdout.log"
    check_err = EVIDENCE / "cuda-check.stderr.log"
    if (digest(check_out) != manifest["cuda_check_stdout_sha256"]
            or digest(check_err) != manifest["cuda_check_stderr_sha256"]):
        raise ValueError("RTX 4090 hardware-check logs changed")
    device = json.loads(check_out.read_text(encoding="utf-16"))
    stderr = check_err.read_text(encoding="utf-16")
    if (device["name"] != "NVIDIA GeForce RTX 4090"
            or device["binary_architecture"] != 89
            or device["kernel"] != "cuda-mont96-v2-warp32"
            or device["curves"] != ["ecdlp-36", "ecdlp-52", "ecdlp-64",
                                    "ecdlp-80", "ecdlp-96", "ss-36",
                                    "ss-52", "bn-96"]
            or device["registers_per_thread"] != 69
            or device["local_bytes_per_thread"] != 0
            or "CUDA session reuse, thread turnover and independent assignment buffers passed"
            not in stderr):
        raise ValueError("warp candidate hardware check failed")
    for curve in device["curves"]:
        if (f"{curve}: hardware arithmetic, initial-state dimensions and batch self-test passed"
                not in stderr):
            raise ValueError(f"missing {curve} GPU self-check")
    task_log = (EVIDENCE / "task.log").read_text(encoding="utf-8")
    if "Comparison complete; completed=4/4 failures=0" not in task_log:
        raise ValueError("guarded signed comparison did not finish")
    rows = [json.loads(line) for line in (EVIDENCE / "results.jsonl").read_text(
        encoding="utf-8-sig").splitlines()]
    if len(rows) != len(CASES):
        raise ValueError("expected four signed solve rows")

    pairs = {}
    for row, (date, variant) in zip(rows, CASES, strict=True):
        name = f"{date}-ecdlp-64-{variant}"
        if (row["date"], row["curve"], row["variant"], row["exit_code"],
                row["verified"], row["timed_out"], row["background_bn_pid"]) != (
                date, "ecdlp-64", variant, 0, True, False, 28808):
            raise ValueError(f"{name}: failed, timed-out or reordered case")
        if PureWindowsPath(row["proof"]).name != f"{name}.proof.json":
            raise ValueError(f"{name}: unexpected proof path")
        proof_path = EVIDENCE / f"{name}.proof.json"
        if digest(proof_path) != manifest["proof_sha256"].get(proof_path.name):
            raise ValueError(f"{name}: proof SHA-256 changed")
        proof = json.loads(proof_path.read_text(encoding="utf-8"))
        original_folder = ("record-sprint-2026-12-14" if date == "2026-12-14"
                           else "daily-extra-2026-12-15")
        original = json.loads((ROOT / "docs/benchmarks" / original_folder /
                               "ecdlp-64.json").read_text(encoding="utf-8"))
        if any(proof[field] != original[field] for field in SIGNED_FIELDS):
            raise ValueError(f"{name}: not the original site-accepted signed target")
        round_number = 34801012 if date == "2026-12-14" else 34829812
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"],
                proof["threads"]) != ("ecdlp-64", "jgajek", round_number, 131072):
            raise ValueError(f"{name}: proof metadata changed")
        output = (EVIDENCE / f"{name}.stdout.log").read_text(encoding="utf-8")
        measured = re.search(r"\(([0-9.]+)s, ([0-9.]+) M ops/s\)", output)
        if not measured:
            raise ValueError(f"{name}: solver stdout lacks measured rate")
        seconds = proof["compute_ms"] / 1000
        rate = proof["total_ops"] / seconds / 1e6
        if (seconds <= 0 or row["wall_seconds"] + 0.05 < seconds
                or abs(seconds - float(measured.group(1))) > 0.001
                or abs(rate - float(measured.group(2))) > 0.02):
            raise ValueError(f"{name}: proof, process and stdout timings disagree")
        audit(proof)
        verified = subprocess.run([str(binary), "verify", str(proof_path)],
                                  capture_output=True, text=True, timeout=30,
                                  check=False)
        if verified.returncode:
            raise ValueError(f"{name}: current native verification failed: {verified.stderr}")
        pairs.setdefault(date, {})[variant] = {
            "wall_seconds": row["wall_seconds"],
            "compute_seconds": seconds,
            "million_ops_per_second": rate,
            "background_bn_pid": row["background_bn_pid"],
        }
    if len(pairs) != 2 or any(set(pair) != {"baseline", "candidate"} for pair in pairs.values()):
        raise ValueError("missing matched signed target")
    return {date: {"baseline": pair["baseline"], "candidate": pair["candidate"],
                   "candidate_rate_change_percent": 100 * (
                       pair["candidate"]["million_ops_per_second"] /
                       pair["baseline"]["million_ops_per_second"] - 1),
                   "same_background_bn_pid": (
                       pair["baseline"]["background_bn_pid"] ==
                       pair["candidate"]["background_bn_pid"])}
            for date, pair in pairs.items()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    print(json.dumps(check(parser.parse_args().binary), indent=2, sort_keys=True))
