"""Re-audit eight complete signed SS-128 solves with paired log extensions."""

import hashlib
import json
import sys
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
HERE = ROOT / "docs/benchmarks/ss128-qfourth-extension-2026-12-23"
DATES = ("2026-12-20", "2026-12-21", "2026-12-22", "2026-12-23")
BASE_RECORD = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
BINARY_SHA256 = "7554fc8231dbdaa62c936f5d370e8a53931b62117c69120db4fd5574a29cfc4b"
EXTENSIONS = {
    "q3": {
        "record": "95b552a8dcadc3801804ee7fe351765f4098f4a35666e824b671c6e1ebeaf7ee",
        "logs": 10611,
        "certificate_sha256": "c240a0dc5c7e5fe385c845f87f2b46b99d63556ec24495e0b275b441ce7f6ef1",
    },
    "q4": {
        "record": "71870eda8beb8c851d241a77b7c74cb1e4336f38154127d785adb5359883c802",
        "logs": 14346,
        "certificate_sha256": "6edfe4d2301cab78ffc87e923e2eb2d81c0f5c886710a2315bff8bcde40e6d27",
        "minimal_certificate_sha256": "64c59c852b44dbe95784169d16b82f9786e3ebcbbad257c11f1917eb684111e8",
    },
}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check() -> dict:
    rows = []
    for date in DATES:
        targets = []
        for variant in ("q3", "q4"):
            proof_bytes = (HERE / f"{date}-{variant}-proof.json").read_bytes()
            stderr_bytes = (HERE / f"{date}-{variant}-stderr.log").read_bytes()
            proof = json.loads(proof_bytes)
            audit(proof)
            if proof["curve_id"] != "ss-128" or proof["handle"] != "jgajek":
                raise ValueError(f"unexpected proof identity for {date} {variant}")
            lines = stderr_bytes.decode("utf-8-sig").splitlines()
            searches = [json.loads(line.removeprefix("Curve-log search: "))
                        for line in lines if line.startswith("Curve-log search: ")]
            extensions = [json.loads(line.removeprefix("Field-log extension: "))
                          for line in lines if line.startswith("Field-log extension: ")]
            if len(searches) != 1 or searches[0]["field_logs_sha256"] != BASE_RECORD:
                raise ValueError(f"missing certified base search for {date} {variant}")
            expected = EXTENSIONS[variant]
            if len(extensions) != 1 or extensions[0]["sha256"] != expected["record"]:
                raise ValueError(f"wrong extension identity for {date} {variant}")
            if extensions[0]["new_ideal_logs"] != expected["logs"]:
                raise ValueError(f"wrong certified-log count for {date} {variant}")
            trials = searches[0]["trials"]
            if len(trials) != 2 or trials[0] != 0 or trials[1] <= 0:
                raise ValueError(f"invalid target trial count for {date} {variant}")
            targets.append((proof["beacon"], proof["public_key_compressed"], proof["message"]))
            rows.append({
                "date": date,
                "variant": variant,
                "compute_ms": proof["compute_ms"],
                "target_trials": trials[1],
                "proof_sha256": digest(proof_bytes),
                "stderr_sha256": digest(stderr_bytes),
            })
        if targets[0] != targets[1]:
            raise ValueError(f"paired proofs use different signed targets on {date}")
    return {
        "schema": "ecdlp-participant/ss128-qfourth-extension-benchmark/v1",
        "binary_sha256": BINARY_SHA256,
        "base_record_sha256": BASE_RECORD,
        "extensions": EXTENSIONS,
        "original_signed_curve_solves": len(rows),
        "independent_curve_signature_checks": True,
        "rows": rows,
    }


if __name__ == "__main__":
    try:
        print(json.dumps(check(), indent=2))
    except (KeyError, ValueError, OSError) as error:
        sys.exit(f"Audit failed: {error}")
