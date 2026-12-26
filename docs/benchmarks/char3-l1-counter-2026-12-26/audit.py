"""Audit the twelve complete signed Char3-163 local-counter comparison solves."""

import argparse
import hashlib
import json
import statistics
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
DATA = Path(__file__).resolve().parent
CONTROL_DIR = ROOT / "docs/benchmarks/char3-parallel-2026-12-26"
SEQUENCE = ["baseline", "candidate", "candidate", "baseline", "baseline", "candidate"]
CANDIDATE_SHA = "b95ebe1084bd567dd6027d28a0e459c3625f5c694636aa579022ae9ad05cc8a2"
COHORTS = {
    "release": {
        "baseline_sha": "27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343",
        "medians_ms": (13981, 14670),
    },
    "same-build": {
        "baseline_sha": "80a598daba731852b7af10b130f2126a423041e81f7c92a8ac941410c76676bc",
        "medians_ms": (15824, 15967),
    },
}


def checked_bytes(path: Path, expected_sha: str, text_file: bool = False) -> bytes:
    data = path.read_bytes()
    if text_file:
        data = data.replace(b"\r\n", b"\n")
    assert hashlib.sha256(data).hexdigest() == expected_sha, path
    return data


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    checked_bytes(DATA / "candidate.patch", "cc5a00b2926643b0ae7fea96d873b06f4dd9439313b8878401e1c69e3cda3c3e", text_file=True)
    checked_bytes(DATA / "run.ps1", "f7dd59192cd6b4ac62a66d0a0aa88e116b27c8d91791898a6884de7048a56cf7", text_file=True)
    control = json.loads((CONTROL_DIR / "live-char3-163.json").read_text(encoding="utf-8-sig"))
    receipt = json.loads((CONTROL_DIR / "live-char3-163-receipt.json").read_text(encoding="utf-8-sig"))
    assert receipt["ok"] is True and receipt["submission"]["id"] == 4026
    assert receipt["submission"]["curveId"] == "char3-163"
    assert receipt["submission"]["round"] == 35146612
    assert receipt["submission"]["signatureHex"] == control["signature_hex"]
    assert receipt["submission"]["publicKeyHex"] == control["public_key_compressed"]
    assert json.loads((DATA / "signed-beacon.json").read_text(encoding="utf-8-sig")) == control["beacon"]

    seen = set()
    for cohort, config in COHORTS.items():
        rows = json.loads((DATA / f"raw-results-{cohort}.json").read_text(encoding="utf-8-sig"))
        assert len(rows) == len(SEQUENCE)
        times = {"baseline": [], "candidate": []}
        for index, (mode, row) in enumerate(zip(SEQUENCE, rows), start=1):
            trial = f"trial-{index:02}-{mode}"
            proof_name = f"{cohort}-{trial}.json"
            assert row["name"] == trial and row["mode"] == mode
            assert row["date"] == "2026-12-26" and row["round"] == 35146612
            assert row["threads"] == 32
            assert row["binary_sha256"] == (config["baseline_sha"] if mode == "baseline" else CANDIDATE_SHA)
            assert proof_name not in seen
            seen.add(proof_name)
            path = DATA / proof_name
            proof = json.loads(checked_bytes(path, row["proof_sha256"]))
            assert proof["curve_id"] == "char3-163" and proof["handle"] == "jgajek"
            assert proof["beacon"]["round"] == 35146612 and proof["threads"] == 32
            assert proof["compute_ms"] == row["compute_ms"]
            assert row["ready_wall_ms"] >= row["compute_ms"]
            assert "+char3-qpa-gevermann-7f046cb-v1" in proof["engine_revision"]
            for key in ("beacon", "public_key_compressed", "message", "signature_hex"):
                assert proof[key] == control[key], (proof_name, key)
            subprocess.run([str(args.binary), "verify", str(path)], check=True, capture_output=True)
            times[mode].append(row["compute_ms"])
        medians = (statistics.median(times["baseline"]), statistics.median(times["candidate"]))
        assert medians == config["medians_ms"]
        print(f"{cohort}: baseline {times['baseline']} median {medians[0]} ms; "
              f"candidate {times['candidate']} median {medians[1]} ms")
    assert seen == {p.name for p in DATA.glob("*-trial-*.json")}
    print("Twelve complete original signed Char3-163 proofs verified")


if __name__ == "__main__":
    main()
