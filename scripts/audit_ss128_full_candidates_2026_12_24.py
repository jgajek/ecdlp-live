"""Audit paired original signed SS-128 proofs for the 16/40-candidate comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit as audit_ecdsa


ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "docs/benchmarks/ss128-full-candidates-2026-12-24/evidence"
FIELD_LOGS = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
FIELDS = ("curve_id", "handle", "beacon", "public_key_compressed", "message", "signature_hex")
DEFAULT_PROOF_SHA256 = "3babe5fc5dff37f04f436997e3b45f25facd7c11e1432ac05ab5a9725cc3673c"
DEFAULT_LOG_SHA256 = "e17b4c25b7d2e6e5cb173d905cbdd28f037fb1cf752c6a60e62d5146397bfec8"


def checked_bytes(path: Path, expected: str) -> bytes:
    data = path.read_bytes()
    actual = hashlib.sha256(data).hexdigest()
    if actual != expected:
        raise ValueError(f"{path}: SHA-256 {actual} != {expected}")
    return data


def one_record(log: str, prefix: str) -> dict:
    records = [line for line in log.splitlines() if line.startswith(prefix)]
    if len(records) != 1:
        raise ValueError(f"expected one {prefix!r} record, got {len(records)}")
    return json.loads(records[0][len(prefix):])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    last_full = None
    for day in range(20, 25):
        date = f"2026-12-{day:02}"
        proofs = {}
        for variant in ("baseline", "full"):
            folder = ARTIFACT / date / variant
            result = json.loads((folder / "result.json").read_text(encoding="ascii"))
            if result["date"] != date or result["variant"] != variant:
                raise ValueError(f"wrong result identity: {folder}")
            proof_path = folder / "proof.json"
            proof = json.loads(checked_bytes(proof_path, result["proof_sha256"]))
            log = checked_bytes(folder / "stderr.log", result["stderr_sha256"]).decode("utf-8")
            if proof["curve_id"] != "ss-128" or proof["handle"] != "jgajek":
                raise ValueError(f"wrong curve or handle: {folder}")
            if proof["compute_ms"] != result["compute_ms"] or proof["threads"] != 16:
                raise ValueError(f"wrong solve timer or worker count: {folder}")
            search = one_record(log, "Curve-log search: ")
            phase = one_record(log, "Quartic phase profile: ")
            cofactor = one_record(log, "Quartic cofactor profile: ")
            if search["field_logs_sha256"] != FIELD_LOGS or search["trials"][1] != result["target_trials"]:
                raise ValueError(f"wrong certified logs or trials: {folder}")
            for key, record in (("basis_ns", phase), ("cofactor_ns", phase),
                                ("completed_families", phase), ("candidate_norms", cofactor)):
                source_key = "cofactors_ns" if key == "cofactor_ns" else key
                if record[source_key] != result[key]:
                    raise ValueError(f"{key} trace mismatch: {folder}")
            # A partial final family may reduce the trial count, but the batched
            # cofactor screen must still use the intended 16/40-vector roster.
            width = 16 if variant == "baseline" else 40
            if cofactor["candidate_norms"] < width * phase["completed_families"]:
                raise ValueError(f"candidate roster too small: {folder}")
            if "Verified beacon. Solving ss-128" not in log:
                raise ValueError(f"missing signed solve start: {folder}")
            audit_ecdsa(proof)
            subprocess.run([str(args.binary), "verify", str(proof_path)], check=True,
                           capture_output=True, text=True)
            proofs[variant] = proof
            rate = result["target_trials"] * 1000 / result["compute_ms"]
            print(f"{date} {variant}: {result['compute_ms']} ms, "
                  f"{result['target_trials']} trials, {rate:.0f} trials/s")
        if any(proofs["baseline"][key] != proofs["full"][key] for key in FIELDS):
            raise ValueError(f"signed target differs between variants: {date}")
        if day == 24:
            last_full = proofs["full"]
    folder = ARTIFACT.parent / "default-2026-12-24"
    proof_path = folder / "proof.json"
    proof = json.loads(checked_bytes(proof_path, DEFAULT_PROOF_SHA256))
    log = checked_bytes(folder / "stderr.log", DEFAULT_LOG_SHA256).decode("utf-8")
    if any(proof[key] != last_full[key] for key in FIELDS):
        raise ValueError("default-path proof differs from the signed December 24 target")
    if proof["compute_ms"] != 4043 or proof["threads"] != 16:
        raise ValueError("default-path timer or worker count differs")
    if one_record(log, "Quartic cofactor profile: ")["candidate_norms"] != 1374040:
        raise ValueError("default-path candidate count differs")
    if one_record(log, "Curve-log search: ")["field_logs_sha256"] != FIELD_LOGS:
        raise ValueError("default-path certified logs differ")
    audit_ecdsa(proof)
    subprocess.run([str(args.binary), "verify", str(proof_path)], check=True,
                   capture_output=True, text=True)
    print("2026-12-24 default path: 4043 ms, 40-vector roster, signed proof verified")


if __name__ == "__main__":
    main()
