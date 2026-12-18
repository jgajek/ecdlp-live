"""Audit the complete signed ECDLP-80 compact-cycle-history comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
CASES = (
    (
        "baseline",
        ROOT / "docs/benchmarks/daily-2026-12-17/cpu80-baseline",
        "results.json",
        "7b69c39bfd0823f4020883c9666489ffd2db9fe237288bc711fdc6d8799326e1",
        "137cde860463b09cd07952c75379f7b2dd8c51b57c115d0c07b8e6be0e17eb73",
        18000,
    ),
    (
        "history_copy",
        ROOT / "docs/benchmarks/cpu80-history-copy-2026-12-18",
        "collector-result.json",
        "b64f196b526eb223e71641fc2e1992b8afd925c51a39e46befa76f06de2de666",
        "3b2a84d07712c1331fe6ccaee4af2a3113901daf05f73e9194d46449ef706863",
        21600,
    ),
    (
        "compact_history",
        ROOT / "docs/benchmarks/cpu80-compact-history-2026-12-18",
        "collector-result.json",
        "95a433469077b9330c6eb965b06b5f07db2f008bf4da2cc77e26aa5d8a465a50",
        "c7309e19eea3e926f7161c53fb506967360ae6ae8bae229bb6c96b5009f247e2",
        21600,
    ),
)
OUTPUT = ROOT / "docs/benchmarks/cpu80-compact-history-2026-12-18/audited-result.json"
PATCH_SHA256 = "984cadc5471b05bb12cc62db286b02bdd7222ff0d6f20d8102c27ce560597a86"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def load_case(label, folder, report_name, binary_sha, proof_sha, seconds, verifier):
    report_bytes = (folder / report_name).read_bytes()
    report = json.loads(report_bytes.decode("utf-8-sig"))
    proof_bytes = (folder / "proof.json").read_bytes()
    proof = json.loads(proof_bytes.decode("utf-8-sig"))
    if not (
        report["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and report["status"] == "verified-native"
        and report["curve"] == proof["curve_id"] == "ecdlp-80"
        and report["date"] == "2026-12-17"
        and report["round"] == proof["beacon"]["round"] == 34887412
        and report["handle"] == proof["handle"] == "jgajek"
        and report["backend"] == "word-seeded-negation"
        and report["threads"] == proof["threads"] == 24
        and report["seconds_budget"] == seconds
        and report["proof"] == "proof.json"
        and report["binary_sha256"] == binary_sha
        and report["proof_sha256"] == proof_sha == digest(proof_bytes)
        and report["reported_compute_ms"] == proof["compute_ms"]
        and report["solve_wall_seconds"] >= proof["compute_ms"] / 1000
        and proof["total_ops"] > 0
    ):
        raise ValueError(f"{label}: incomplete or mismatched signed solve")
    audit(proof)
    subprocess.run(
        [str(verifier), "verify", str(folder / "proof.json")],
        check=True,
        capture_output=True,
    )
    return report, proof, report_bytes


def report(verifier):
    loaded = {}
    for label, folder, report_name, binary_sha, proof_sha, seconds in CASES:
        result, proof, result_bytes = load_case(
            label, folder, report_name, binary_sha, proof_sha, seconds, verifier
        )
        loaded[label] = (result, proof, result_bytes)
    reference = loaded["baseline"][1]
    for label, (_, proof, _) in loaded.items():
        if not (
            proof["beacon"] == reference["beacon"]
            and proof["public_key_compressed"] == reference["public_key_compressed"]
            and proof["signature_hex"] == reference["signature_hex"]
            and proof["engine_revision"] == reference["engine_revision"]
        ):
            raise ValueError(f"{label}: signed target differs from baseline")
    cases = {}
    for label, (result, proof, result_bytes) in loaded.items():
        cases[label] = {
            "report_sha256": digest(result_bytes),
            "proof_sha256": result["proof_sha256"],
            "binary_sha256": result["binary_sha256"],
            "wall_seconds": result["solve_wall_seconds"],
            "operations": proof["total_ops"],
            "operations_per_second": round(
                proof["total_ops"] / result["solve_wall_seconds"], 3
            ),
        }
    old_rate = cases["history_copy"]["operations_per_second"]
    new_rate = cases["compact_history"]["operations_per_second"]
    folder = CASES[2][1]
    logs = {path.name: digest(path.read_bytes()) for path in sorted(folder.glob("*.log"))}
    if set(logs) != {"solve.stderr.log", "solve.stdout.log", "verify.stdout.log"}:
        raise ValueError("compact-history raw log set incomplete")
    patch_sha256 = digest((folder / "candidate.patch").read_bytes())
    if patch_sha256 != PATCH_SHA256:
        raise ValueError("compact-history source patch differs from archived candidate")
    return {
        "machine": "Windows 11 x64, i9-14900K; RTX 4090 concurrently searching BN-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "candidate_source_commit": "f846847",
        "candidate_patch_sha256": patch_sha256,
        "cases": cases,
        "observed_rate_gain_over_history_copy_percent": round(
            100 * (new_rate / old_rate - 1), 3
        ),
        "candidate_log_sha256": logs,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    data = report(args.binary)
    if args.write:
        OUTPUT.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    elif json.loads(OUTPUT.read_text(encoding="utf-8")) != data:
        raise ValueError("CPU80 compact-history report differs from exact signed evidence")
    print(
        "Audited compact-history ECDLP-80 signed proof; "
        f"observed operation-rate gain {data['observed_rate_gain_over_history_copy_percent']:.3f}%"
    )


if __name__ == "__main__":
    main()
