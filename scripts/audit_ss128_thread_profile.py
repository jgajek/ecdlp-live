"""Audit two complete signed SS-128 solves and their CPU phase traces."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit as audit_ecdsa


ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "docs/benchmarks/ss128-thread-profile-2026-12-24"
BASELINE = ROOT / "docs/benchmarks/daily-2026-12-24/ss128/ss-128-35089012-jgajek.json"
FIELD_LOGS = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
CASES = {
    16: {
        "compute_ms": 8475,
        "trials": 2298138,
        "proof_sha256": "37a4a2cea60320fda6d901eef06a77bee97cd13c7f3c624ffdf6d68078c45ff1",
        "log_sha256": "e77367acbc71472692ee2ec89426143ed3e9fbb1c7db08a5c2143d2558e1e7db",
    },
    32: {
        "compute_ms": 4172,
        "trials": 1159322,
        "proof_sha256": "d660d7b45d2d480c1dc7f996b31b5262cd79ccd2c9dbf64d314c2f8c2122d4ad",
        "log_sha256": "d150d3a52679ae22f6fe387b8fefc6f80648f89be1d7060bb6a2e395b842a0cc",
    },
}


def check(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def read_checked(path: Path, digest: str) -> bytes:
    data = path.read_bytes()
    check(hashlib.sha256(data).hexdigest() == digest, f"{path}: byte hash changed")
    return data


def log_record(log: str, prefix: str) -> dict:
    lines = [line for line in log.splitlines() if line.startswith(prefix)]
    check(len(lines) == 1, f"expected one {prefix} line")
    return json.loads(lines[0][len(prefix):])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    baseline = json.loads(BASELINE.read_text(encoding="utf-8"))
    for threads, expected in CASES.items():
        path = ARTIFACT / f"proof{threads}.json"
        proof = json.loads(read_checked(path, expected["proof_sha256"]))
        for key in ("curve_id", "handle", "beacon", "public_key_compressed", "message", "signature_hex"):
            check(proof[key] == baseline[key], f"{threads}: {key} differs from accepted proof")
        check(proof["curve_id"] == "ss-128" and proof["threads"] == threads,
              f"{threads}: curve or thread count")
        check(proof["compute_ms"] == expected["compute_ms"], f"{threads}: timer")
        check(proof["total_ops"] == 0 and proof["engine_revision"].endswith(
            "+tate-quartic-smooth-lift-v1"), f"{threads}: solver method")
        audit_ecdsa(proof)
        subprocess.run([str(args.binary), "verify", str(path)], check=True,
                       capture_output=True, text=True)
        log = read_checked(ARTIFACT / f"stderr{threads}.log", expected["log_sha256"])
        text = log.decode("utf-8")
        check("Verified beacon. Solving ss-128" in text, f"{threads}: solve start")
        phase = log_record(text, "Quartic phase profile: ")
        cofactor = log_record(text, "Quartic cofactor profile: ")
        search = log_record(text, "Curve-log search: ")
        check(search["method"] == "tate-dual-side-smooth-lift/v1"
              and search["field_logs_sha256"] == FIELD_LOGS
              and search["trials"] == [0, expected["trials"]],
              f"{threads}: certified-log search trace")
        check(phase["basis_ns"] > 0 and phase["cofactors_ns"] > 0
              and phase["completed_families"] > 0 and cofactor["candidate_norms"] > 0,
              f"{threads}: phase trace")
        print(f"{threads} threads: {expected['compute_ms']} ms, "
              f"{expected['trials']} trials, signed proof verified")


if __name__ == "__main__":
    main()
