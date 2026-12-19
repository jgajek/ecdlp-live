"""Replay complete signed SS-128 CPU-affinity comparison evidence."""

import argparse
import json
from pathlib import Path
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
RECORD = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
BASE = ROOT / "docs/benchmarks/daily-2026-12-19/ss-128"
PAIR = ROOT / "docs/benchmarks/ss128-affinity-2026-12-19"
CASES = (
    (BASE / "ss-128-34945012-jgajek.json", BASE / "ss-128.stdout.log",
     BASE / "ss-128.stderr.log", 16, 413008, 1524035),
    (PAIR / "p8/proof.json", PAIR / "p8/stdout.log", PAIR / "p8/stderr.log",
     8, 409876, 1461267),
    (PAIR / "p16/proof.json", PAIR / "p16/stdout.log", PAIR / "p16/stderr.log",
     16, 369320, 1465107),
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def inspect(case, binary):
    proof_path, stdout_path, stderr_path, threads, milliseconds, trials = case
    proof = json.loads(proof_path.read_text(encoding="utf-8"))
    require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek", "wrong curve or handle")
    require(proof["beacon"]["round"] == 34945012, "wrong signed round")
    require(proof["threads"] == threads and proof["compute_ms"] == milliseconds,
            "proof resources or duration changed")
    require(proof["engine_revision"].endswith("+tate-quartic-smooth-lift-v1"),
            "wrong solve method")
    stdout = stdout_path.read_text(encoding="utf-8-sig")
    matches = re.findall(r"\(([0-9]+\.[0-9]{3})s, including certified precomputation replay\)", stdout)
    require(matches == [f"{milliseconds / 1000:.3f}"], "stdout timer disagrees with proof")
    stderr = stderr_path.read_text(encoding="utf-8-sig")
    telemetry = re.findall(r"^Curve-log search: (\{.*\})$", stderr, re.MULTILINE)
    require(len(telemetry) == 1, "missing or duplicated curve-log telemetry")
    record = json.loads(telemetry[0])
    require(record == {"field_logs_sha256": RECORD, "method": "tate-dual-side-smooth-lift/v1",
                       "trials": [0, trials]}, "trial count or certified logs changed")
    completed = subprocess.run([str(binary), "verify", str(proof_path)], capture_output=True,
                               text=True, timeout=30, check=False)
    require(completed.returncode == 0, f"native proof verification failed: {completed.stderr}")
    audit(proof)
    return proof


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    proofs = [inspect(case, args.binary) for case in CASES]
    for proof in proofs[1:]:
        for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
            require(proof[field] == proofs[0][field], f"signed target or answer changed: {field}")
    base_rate = CASES[0][5] * 1000 / CASES[0][4]
    pinned_rate = CASES[2][5] * 1000 / CASES[2][4]
    print(f"Three complete signed SS-128 proofs verified; pinned 16-worker trial rate "
          f"{(pinned_rate / base_rate - 1) * 100:+.3f}% on this target.")


if __name__ == "__main__":
    main()
