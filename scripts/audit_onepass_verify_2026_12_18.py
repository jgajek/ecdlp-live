"""Audit complete signed CPU/CUDA solves comparing proof verification paths."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import subprocess
import tempfile
from zipfile import ZipFile

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/benchmarks/onepass-verify-2026-12-18"
ROUNDS = {"day17": 34887412, "day18": 34916212}
CASES = {
    "baseline-first": ("day18", "cuda-bsgs"),
    "baseline-day17": ("day17", "cuda-bsgs"),
    "candidate-day17": ("day17", "cuda-bsgs"),
    "candidate-day18": ("day18", "cuda-bsgs"),
    "baseline-repeat-day18": ("day18", "cuda-bsgs"),
    "baseline-repeat-day17": ("day17", "cuda-bsgs"),
    "baseline-cpu-day17": ("day17", "cpu"),
    "candidate-cpu-day17": ("day17", "cpu"),
    "baseline-cpu-repeat-day17": ("day17", "cpu"),
    "baseline-cpu-day18": ("day18", "cpu"),
    "candidate-cpu-day18": ("day18", "cpu"),
    "baseline-cpu-repeat-day18": ("day18", "cpu"),
}
CUDA_CURVES = ("ecdlp-36", "ss-36", "ecdlp-52", "ss-52")
CPU_CURVES = ("ecdlp-36", "ss-36")
BINARIES = {
    "baseline": "84461fb5efa9ed80355bc0115287d88d9e07fc71338a4e994f303e584c9586b7",
    "candidate": "0d286b4225c3f624bb82557eb632a44b8f3da859fbaf786f3f5869fbccda6c83",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def report(binary):
    signatures = {}
    rows = []
    archive = DATA / "evidence.zip"
    expected_files = set()
    with ZipFile(archive) as z, tempfile.TemporaryDirectory(prefix="ecdlp-onepass-") as temp:
        for case, (day, backend) in CASES.items():
            round_number = ROUNDS[day]
            curves = CUDA_CURVES if backend == "cuda-bsgs" else CPU_CURVES
            expected_files.update((f"{case}.stdout.log", f"{case}.stderr.log"))
            for curve in curves:
                stem = f"{curve}-{round_number}-jgajek"
                proof_name = f"{case}/{stem}.json"
                outcome_name = f"{case}/{stem}-outcome.json"
                expected_files.update((proof_name, outcome_name))
                proof_bytes = z.read(proof_name)
                outcome_bytes = z.read(outcome_name)
                proof = json.loads(proof_bytes)
                outcome = json.loads(outcome_bytes)
                if not (
                    outcome["curve"] == proof["curve_id"] == curve
                    and outcome["round"] == proof["beacon"]["round"] == round_number
                    and proof["handle"] == "jgajek"
                    and outcome["backend"] == backend
                    and outcome["status"] == "dry-run-verified"
                    and outcome["receipt"] is None
                    and PureWindowsPath(outcome["proof"]).name == f"{stem}.json"
                    and proof["compute_ms"] <= outcome["post_beacon_proof_seconds"] * 1000
                ):
                    raise ValueError(f"{case}/{curve}: signed-solve identity or timing mismatch")
                audit(proof)
                proof_path = Path(temp) / f"{case}-{stem}.json"
                proof_path.write_bytes(proof_bytes)
                subprocess.run([str(binary), "verify", str(proof_path)], check=True, capture_output=True)
                key = (round_number, curve)
                identity = (proof["public_key_compressed"], proof["signature_hex"])
                if key in signatures and identity != signatures[key]:
                    raise ValueError(f"{case}/{curve}: deterministic proof differs")
                signatures[key] = identity
                rows.append({
                    "case": case,
                    "curve": curve,
                    "round": round_number,
                    "backend": backend,
                    "proof_sha256": digest(proof_bytes),
                    "outcome_sha256": digest(outcome_bytes),
                    "beacon_ms": round(outcome["beacon_elapsed_seconds"] * 1000, 3),
                    "proof_ms": round(outcome["post_beacon_proof_seconds"] * 1000, 3),
                    "compute_ms": proof["compute_ms"],
                })
        if set(z.namelist()) != expected_files:
            raise ValueError("unexpected files in signed-solve archive")
        logs = {name: digest(z.read(name)) for name in sorted(expected_files) if name.endswith(".log")}
    if len(rows) != 36 or len(logs) != 24:
        raise ValueError("incomplete signed-solve evidence")
    return {"machine": "Windows 11 x64, i9-14900K, RTX 4090", "binary_sha256": BINARIES,
            "evidence_zip_sha256": digest(archive.read_bytes()),
            "comparison": "complete offline original signed targets; no site submission",
            "runs": rows, "logs_sha256": logs}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    result = report(args.binary)
    path = DATA / "audited-results.json"
    if args.write:
        path.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    elif json.loads(path.read_text(encoding="utf-8")) != result:
        raise ValueError("signed-solve report differs from archived proof and outcome bytes")
    print(f"Audited {len(result['runs'])} complete signed CPU/CUDA solves and {len(result['logs_sha256'])} raw logs")


if __name__ == "__main__":
    main()
