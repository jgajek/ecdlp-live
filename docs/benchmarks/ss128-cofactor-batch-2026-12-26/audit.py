"""Audit actual signed SS-128 solves for cofactor batch sizes 8, 16 and 40."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
EVIDENCE = HERE / "evidence"
DATES = ("2026-12-20", "2026-12-21", "2026-12-22", "2026-12-23", "2026-12-24")
THREE_WAY = {"2026-12-20", "2026-12-22", "2026-12-24"}
DEFAULT_DATE = "2026-12-24"
LOGS_SHA = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
FILES = {"proof.json", "result.json", "stdout.log", "stderr.log"}


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def one_json_line(path: Path, prefix: str) -> dict:
    matches = [json.loads(line.removeprefix(prefix)) for line in path.read_text(encoding="utf-8").splitlines()
               if line.startswith(prefix)]
    assert len(matches) == 1, f"{path}: {prefix}"
    return matches[0]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="native verifier executable")
    parser.add_argument("--git-index", action="store_true", help="also check staged Git blob bytes")
    args = parser.parse_args()
    manifest = json.loads((HERE / "manifest.json").read_text(encoding="ascii"))
    expected = {
        f"{date}/{batch}/{name}"
        for date in DATES
        for batch in (("8", "16", "40", "default") if date == DEFAULT_DATE
                      else ("8", "16", "40") if date in THREE_WAY else ("16", "40"))
        for name in FILES
    }
    assert len(manifest) == len(expected) == 56
    assert {item["path"] for item in manifest} == expected
    for item in manifest:
        path = EVIDENCE / item["path"]
        assert path.stat().st_size == item["bytes"]
        assert digest(path) == item["sha256"], item["path"]
        if args.git_index:
            blob = subprocess.check_output(
                ["git", "show", f":docs/benchmarks/ss128-cofactor-batch-2026-12-26/evidence/{item['path']}"],
                cwd=REPO,
            )
            assert hashlib.sha256(blob).hexdigest() == item["sha256"], item["path"]

    totals = {batch: [0, 0, 0] for batch in ("8", "16", "40")}
    for date in DATES:
        arms = {}
        for batch in (("8", "16", "40", "default") if date == DEFAULT_DATE
                      else ("8", "16", "40") if date in THREE_WAY else ("16", "40")):
            folder = EVIDENCE / date / batch
            proof_path = folder / "proof.json"
            proof = json.loads(proof_path.read_text(encoding="utf-8"))
            result = json.loads((folder / "result.json").read_text(encoding="utf-8"))
            stderr_path = folder / "stderr.log"
            phase = one_json_line(stderr_path, "Quartic phase profile: ")
            cofactor = one_json_line(stderr_path, "Quartic cofactor profile: ")
            search = one_json_line(stderr_path, "Curve-log search: ")
            assert result["date"] == date and result["batch"] == batch
            assert proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek"
            assert proof["threads"] == 16 and proof["compute_ms"] == result["compute_ms"]
            assert proof["beacon"]["round"] > 0
            assert result["proof_sha256"] == digest(proof_path)
            assert result["stderr_sha256"] == digest(stderr_path)
            assert result["target_trials"] == search["trials"][1]
            assert result["completed_families"] == phase["completed_families"]
            assert result["candidate_norms"] == cofactor["candidate_norms"]
            assert result["basis_ns"] == phase["basis_ns"]
            assert result["cofactor_ns"] == phase["cofactors_ns"]
            assert search["field_logs_sha256"] == LOGS_SHA
            groups = {"8": 5, "16": 3, "40": 1, "default": 3}[batch]
            assert groups * phase["completed_families"] <= cofactor["calls"]
            assert cofactor["calls"] <= groups * (phase["completed_families"] + 64)
            subprocess.run([sys.executable, str(REPO / "scripts/audit_ecdsa.py"), str(proof_path)],
                           check=True, capture_output=True)
            if args.binary:
                subprocess.run([str(args.binary.resolve()), "verify", str(proof_path)],
                               check=True, capture_output=True)
            arms[batch] = proof
            if batch != "default":
                totals[batch][0] += result["target_trials"]
                totals[batch][1] += result["compute_ms"]
                totals[batch][2] += result["cofactor_ns"]
        baseline = arms["40"]
        for batch, proof in arms.items():
            for key in ("beacon", "public_key_compressed", "message", "signature_hex",
                        "engine_revision"):
                assert proof[key] == baseline[key], f"{date}/{batch}: {key}"
    for batch, (trials, ms, cofactor_ns) in totals.items():
        print(f"{batch}: {trials:,} trials / {ms / 1000:.3f} s = "
              f"{1000 * trials / ms:,.0f} trials/s; cofactor {cofactor_ns:,} worker ns")
    print("14 complete same-target signed SS-128 proofs audited")


if __name__ == "__main__":
    main()
