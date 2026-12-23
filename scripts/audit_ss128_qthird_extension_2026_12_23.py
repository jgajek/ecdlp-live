"""Audit complete signed SS-128 solves paired by certified-log coverage."""

import hashlib
import json
import sys
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
HERE = ROOT / "docs/benchmarks/ss128-qthird-extension-2026-12-23"
DATES = ("2026-12-20", "2026-12-21", "2026-12-22", "2026-12-23")
BASE_RECORD = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
EXTENSION_RECORD = "95b552a8dcadc3801804ee7fe351765f4098f4a35666e824b671c6e1ebeaf7ee"
BINARY_SHA256 = "9ddf7000ac6c83a3e4d0f354a0afa10d5565190cbf58fd8d7000e58118295006"
CERTIFICATE_SHA256 = "c240a0dc5c7e5fe385c845f87f2b46b99d63556ec24495e0b275b441ce7f6ef1"


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check() -> dict:
    rows = []
    for date in DATES:
        pair = []
        for variant in ("base", "extended"):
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
            if len(extensions) != (variant == "extended"):
                raise ValueError(f"wrong extension use for {date} {variant}")
            if extensions and (extensions[0]["sha256"] != EXTENSION_RECORD
                               or extensions[0]["new_ideal_logs"] != 10611):
                raise ValueError(f"wrong extension identity for {date}")
            trials = searches[0]["trials"]
            if len(trials) != 2 or trials[0] != 0 or trials[1] <= 0:
                raise ValueError(f"invalid target trial count for {date} {variant}")
            pair.append((proof["beacon"], proof["public_key_compressed"], proof["message"]))
            rows.append({
                "date": date,
                "variant": variant,
                "compute_ms": proof["compute_ms"],
                "target_trials": trials[1],
                "proof_sha256": digest(proof_bytes),
                "stderr_sha256": digest(stderr_bytes),
            })
        if pair[0] != pair[1]:
            raise ValueError(f"paired proofs use different signed targets on {date}")
    return {
        "schema": "ecdlp-participant/ss128-qthird-extension-benchmark/v1",
        "binary_sha256": BINARY_SHA256,
        "base_record_sha256": BASE_RECORD,
        "extension_record_sha256": EXTENSION_RECORD,
        "extension_certificate_sha256": CERTIFICATE_SHA256,
        "original_signed_curve_solves": len(rows),
        "independent_curve_signature_checks": True,
        "rows": rows,
    }


if __name__ == "__main__":
    try:
        print(json.dumps(check(), indent=2))
    except (KeyError, ValueError, OSError) as error:
        sys.exit(f"Audit failed: {error}")
