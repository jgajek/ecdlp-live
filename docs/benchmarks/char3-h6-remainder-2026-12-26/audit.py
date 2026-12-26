"""Audit twelve signed Char3-163 quadratic-remainder comparison proofs."""

import argparse
import hashlib
import json
import statistics
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
DATA = Path(__file__).resolve().parent
BASELINE_SHA = "80a598daba731852b7af10b130f2126a423041e81f7c92a8ac941410c76676bc"
CANDIDATE_SHA = "53bc6770dfecfbe32d374d9f74e3c3091241d15298c63bb2fa79d98a9e5d2c7c"
COHORTS = {
    "dec25": {
        "date": "2026-12-25", "round": 35117812, "proof_id": 3961,
        "sequence": ["candidate", "baseline", "baseline", "candidate", "candidate", "baseline"],
        "control": ROOT / "docs/benchmarks/daily-2026-12-25/char3-163-35117812-jgajek.json",
        "receipt": ROOT / "docs/benchmarks/daily-2026-12-25/char3-163-35117812-jgajek-receipt.json",
        "medians_ms": (19289, 20026),
    },
    "dec26": {
        "date": "2026-12-26", "round": 35146612, "proof_id": 4026,
        "sequence": ["baseline", "candidate", "candidate", "baseline", "baseline", "candidate"],
        "control": ROOT / "docs/benchmarks/char3-parallel-2026-12-26/live-char3-163.json",
        "receipt": ROOT / "docs/benchmarks/char3-parallel-2026-12-26/live-char3-163-receipt.json",
        "medians_ms": (15744, 15536),
    },
}
ARTIFACT_SHA = {
    "candidate.patch": "6a987fa1ff6d920b2a4e666427c8b7f351f40acf3bd10906b4075c183f23c995",
    "reference-test.cpp": "8d9b35f784b46059bad8cd675acc2fe00b96cc491327a72dff4bf11900781226",
    "run.ps1": "b3a5f0bf61a8279045dd044a57b8da9088f511e7f0eed732c6b22d50bae2f4b9",
    "signed-beacon-2026-12-25.json": "13f2b6d3282ae3a754a84bb45f198dfb7ee2f8183a3e4b47fe96d3c38a9b8eea",
    "signed-beacon-2026-12-26.json": "d430aca5f910b014d020b226ecf0904e169726cbcd50fad8f5e01bbd78239333",
}


def checked(path: Path, expected_sha: str, text_file: bool = False) -> bytes:
    data = path.read_bytes()
    if text_file:
        data = data.replace(b"\r\n", b"\n")
    assert hashlib.sha256(data).hexdigest() == expected_sha, path
    return data


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    for name, sha in ARTIFACT_SHA.items():
        checked(DATA / name, sha, text_file=True)
    seen = set()
    for cohort, config in COHORTS.items():
        control = json.loads(config["control"].read_text(encoding="utf-8-sig"))
        receipt = json.loads(config["receipt"].read_text(encoding="utf-8-sig"))
        submission = receipt["submission"]
        assert receipt["ok"] is True and submission["id"] == config["proof_id"]
        assert submission["curveId"] == "char3-163" and submission["round"] == config["round"]
        assert submission["signatureHex"] == control["signature_hex"]
        assert submission["publicKeyHex"] == control["public_key_compressed"]
        beacon = json.loads((DATA / f"signed-beacon-{config['date']}.json").read_text(encoding="utf-8-sig"))
        assert beacon == control["beacon"]
        rows = json.loads((DATA / f"raw-results-{cohort}.json").read_text(encoding="utf-8-sig"))
        assert len(rows) == 6
        times = {"baseline": [], "candidate": []}
        for index, (mode, row) in enumerate(zip(config["sequence"], rows), start=1):
            name = f"trial-{index:02}-{mode}"
            filename = f"{cohort}-{name}.json"
            assert row["name"] == name and row["mode"] == mode
            assert row["round"] == config["round"] and row["date"] == config["date"]
            assert row["threads"] == 32
            assert row["binary_sha256"] == (BASELINE_SHA if mode == "baseline" else CANDIDATE_SHA)
            assert filename not in seen
            seen.add(filename)
            path = DATA / filename
            proof = json.loads(checked(path, row["proof_sha256"]))
            assert proof["curve_id"] == "char3-163" and proof["handle"] == "jgajek"
            assert proof["threads"] == 32 and proof["compute_ms"] == row["compute_ms"]
            assert row["ready_wall_ms"] >= row["compute_ms"]
            assert "+char3-qpa-gevermann-7f046cb-v1" in proof["engine_revision"]
            for key in ("beacon", "public_key_compressed", "message", "signature_hex"):
                assert proof[key] == control[key], (filename, key)
            subprocess.run([str(args.binary), "verify", str(path)], check=True, capture_output=True)
            times[mode].append(row["compute_ms"])
        medians = (statistics.median(times["baseline"]), statistics.median(times["candidate"]))
        assert medians == config["medians_ms"]
        print(f"{config['date']}: baseline {times['baseline']} median {medians[0]} ms; "
              f"candidate {times['candidate']} median {medians[1]} ms")
    assert seen == {p.name for p in DATA.glob("dec2?-trial-*.json")}
    print("Twelve complete original signed Char3-163 proofs verified")


if __name__ == "__main__":
    main()
