"""Check six signed SS-128 balanced-product workstation comparisons."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-balanced-product-2026-12-25"
BASELINE_SHA = "9d5d6845432f7da4da26a829012a812f46d786fded71f61724948265121a28d1"
CANDIDATE_SHA = "db257da544528f404a0393a5092b101af39f1efeb94502ef0f1669642724f041"
LOGS_SHA = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
SWITCH_PAIRS = ("dec19", "dec20")
RELEASE_PAIRS = ("dec21", "dec22", "dec23", "dec24")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check_manifest(check_git_blobs: bool) -> None:
    entries = json.loads((EVIDENCE / "manifest.json").read_text(encoding="utf-8"))
    assert len(entries) == 44
    assert len({item["path"] for item in entries}) == len(entries)
    for item in entries:
        relative = Path(item["path"])
        assert not relative.is_absolute() and ".." not in relative.parts
        assert digest(EVIDENCE / relative) == item["sha256"]
        if check_git_blobs:
            blob = subprocess.check_output(
                ["git", "show", f"HEAD:docs/benchmarks/ss128-balanced-product-2026-12-25/{item['path']}"],
                cwd=ROOT,
            )
            assert hashlib.sha256(blob).hexdigest() == item["sha256"]


def check_arm(day: str, arm: str, record: dict, binary: Path | None) -> tuple[int, int]:
    folder = EVIDENCE / day / arm
    proof_path = folder / "proof.json"
    proof = json.loads(proof_path.read_text(encoding="utf-8"))
    assert proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek"
    expected_binary = CANDIDATE_SHA if day in SWITCH_PAIRS or arm == "candidate" else BASELINE_SHA
    assert record["binary_sha256"].lower() == expected_binary
    assert digest(proof_path) == record["proof_sha256"].lower()
    assert proof["signature_hex"] == record["signature_hex"]
    assert proof["compute_ms"] == record["compute_ms"]
    assert record["trials"] > 0 and record["compute_ms"] > 0
    assert math.isclose(
        record["trials_per_second"],
        record["trials"] * 1000 / record["compute_ms"],
        rel_tol=1e-12,
    )
    lines = (folder / "stderr.log").read_text(encoding="utf-8").splitlines()
    telemetry = [json.loads(line.removeprefix("Curve-log search: ")) for line in lines
                 if line.startswith("Curve-log search: ")]
    assert len(telemetry) == 1
    assert telemetry[0]["field_logs_sha256"] == LOGS_SHA
    assert telemetry[0]["trials"][1] == record["trials"]
    subprocess.run([sys.executable, str(ROOT / "scripts/audit_ecdsa.py"), str(proof_path)],
                   check=True, stdout=subprocess.DEVNULL)
    if binary is not None:
        subprocess.run([str(binary), "verify", str(proof_path)],
                       check=True, stdout=subprocess.DEVNULL)
    return record["trials"], record["compute_ms"]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="optional native verifier executable")
    parser.add_argument("--git-blobs", action="store_true", help="also hash the committed Git blobs")
    args = parser.parse_args()
    check_manifest(args.git_blobs)
    totals = {"baseline": [0, 0], "candidate": [0, 0]}
    switch_totals = {"baseline": [0, 0], "candidate": [0, 0]}
    for day in SWITCH_PAIRS + RELEASE_PAIRS:
        summary = json.loads((EVIDENCE / day / "summary.json").read_text(encoding="utf-8"))
        assert summary["date"] == f"2026-12-{day[-2:]}" and summary["submitted"] is False
        records = {record["name"]: record for record in summary["results"]}
        assert set(records) == set(totals)
        proofs = {
            arm: json.loads((EVIDENCE / day / arm / "proof.json").read_text(encoding="utf-8"))
            for arm in totals
        }
        assert proofs["baseline"]["beacon"] == proofs["candidate"]["beacon"]
        assert proofs["baseline"]["public_key_compressed"] == proofs["candidate"]["public_key_compressed"]
        assert proofs["baseline"]["signature_hex"] == proofs["candidate"]["signature_hex"]
        for arm in totals:
            trials, ms = check_arm(day, arm, records[arm], args.binary)
            cohort_totals = switch_totals if day in SWITCH_PAIRS else totals
            cohort_totals[arm][0] += trials
            cohort_totals[arm][1] += ms
        base_rate = records["baseline"]["trials_per_second"]
        candidate_rate = records["candidate"]["trials_per_second"]
        print(f"{day}: {base_rate:,.0f} -> {candidate_rate:,.0f} trials/s "
              f"({100 * (candidate_rate / base_rate - 1):+.2f}%)")
    for label, cohort in (("Released-control", totals), ("Same-binary switch", switch_totals)):
        base_total = cohort["baseline"][0] * 1000 / cohort["baseline"][1]
        candidate_total = cohort["candidate"][0] * 1000 / cohort["candidate"][1]
        print(f"{label}: {base_total:,.0f} -> {candidate_total:,.0f} trials/s "
              f"({100 * (candidate_total / base_total - 1):+.2f}%)")
    print("12 signed proofs audited")


if __name__ == "__main__":
    main()
