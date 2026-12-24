"""Audit the five same-target signed SS-128 solves for 40 versus 80 lifts."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit as audit_ecdsa


ROOT = Path(__file__).resolve().parent.parent
EVIDENCE = ROOT / "docs/benchmarks/ss128-80-candidates-2026-12-24/evidence"
FIELD_LOGS = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
TARGET_FIELDS = (
    "curve_id", "handle", "beacon", "public_key_compressed", "message", "signature_hex"
)


def checked_bytes(path: Path, expected: str) -> bytes:
    data = path.read_bytes()
    actual = hashlib.sha256(data).hexdigest()
    if actual != expected:
        raise ValueError(f"{path}: SHA-256 {actual} != {expected}")
    return data


def one_record(log: str, prefix: str) -> dict:
    rows = [line for line in log.splitlines() if line.startswith(prefix)]
    if len(rows) != 1:
        raise ValueError(f"expected one {prefix!r} record, got {len(rows)}")
    return json.loads(rows[0][len(prefix):])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    totals = {"40": {"ms": 0, "trials": 0}, "80": {"ms": 0, "trials": 0}}
    wins = {"40": 0, "80": 0}
    for day in range(20, 25):
        date = f"2026-12-{day:02}"
        proofs = {}
        durations = {}
        for roster in ("40", "80"):
            folder = EVIDENCE / date / roster
            result = json.loads((folder / "result.json").read_text(encoding="ascii"))
            if result["date"] != date or result["roster"] != roster:
                raise ValueError(f"wrong result identity: {folder}")
            proof_path = folder / "proof.json"
            proof = json.loads(checked_bytes(proof_path, result["proof_sha256"]))
            log = checked_bytes(folder / "stderr.log", result["stderr_sha256"]).decode()
            if proof["curve_id"] != "ss-128" or proof["handle"] != "jgajek":
                raise ValueError(f"wrong curve or handle: {folder}")
            if proof["compute_ms"] != result["compute_ms"] or proof["threads"] != 16:
                raise ValueError(f"wrong timer or thread count: {folder}")
            search = one_record(log, "Curve-log search: ")
            phase = one_record(log, "Quartic phase profile: ")
            cofactor = one_record(log, "Quartic cofactor profile: ")
            if search["field_logs_sha256"] != FIELD_LOGS:
                raise ValueError(f"certified logs differ: {folder}")
            if search["trials"][1] != result["target_trials"]:
                raise ValueError(f"target trial count differs: {folder}")
            for key, actual in (
                ("completed_families", phase["completed_families"]),
                ("candidate_norms", cofactor["candidate_norms"]),
                ("basis_ns", phase["basis_ns"]),
                ("cofactor_ns", phase["cofactors_ns"]),
            ):
                if result[key] != actual:
                    raise ValueError(f"{key} trace mismatch: {folder}")
            if cofactor["candidate_norms"] < int(roster) * phase["completed_families"]:
                raise ValueError(f"candidate roster too small: {folder}")
            if "Verified beacon. Solving ss-128" not in log:
                raise ValueError(f"missing signed solve start: {folder}")
            audit_ecdsa(proof)
            subprocess.run(
                [str(args.binary), "verify", str(proof_path)],
                check=True, capture_output=True, text=True,
            )
            proofs[roster] = proof
            durations[roster] = result["compute_ms"]
            totals[roster]["ms"] += result["compute_ms"]
            totals[roster]["trials"] += result["target_trials"]
            print(
                f"{date} {roster}: {result['compute_ms']} ms, "
                f"{result['target_trials']} trials, "
                f"{result['target_trials'] * 1000 / result['compute_ms']:.0f} trials/s"
            )
        if any(proofs["40"][field] != proofs["80"][field] for field in TARGET_FIELDS):
            raise ValueError(f"signed target differs: {date}")
        if durations["40"] == durations["80"]:
            raise ValueError(f"tied solve timer, classify separately: {date}")
        wins[min(durations, key=durations.get)] += 1
    for roster in ("40", "80"):
        data = totals[roster]
        print(f"{roster}: {wins[roster]}/5 wins, {data['ms']} ms, "
              f"{data['trials'] * 1000 / data['ms']:.0f} aggregate trials/s")


if __name__ == "__main__":
    main()
