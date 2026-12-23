"""Re-audit the eight signed SS-128 q5/joined full-source comparison solves."""

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
HERE = ROOT / "docs/benchmarks/ss128-qfifth-full-2026-12-23"
DATES = ("2026-12-20", "2026-12-21", "2026-12-22", "2026-12-23")
BASE_RECORD = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
BINARY_SHA256 = "a5b369fc88644ee49c684d66717562bfe3bfd2d342634f5915788ce02e47d84f"
EXTENSIONS = {
    "q5": {
        "record": "c40ee3139f070b364128fc5ed13de286bf69abd19c3b92878b01cf93277249a1",
        "logs": 16846,
        "certificate_sha256": "6f0ac4100b02f3c9e9e0d4f395fd9fe99d0553fcc86b312a658704ea083bf144",
    },
    "joined": {
        "record": "3889d39e2fbb42e322bcc58f49bb93ec70c3676ce88009a21abadfa9b63624fc",
        "logs": 17094,
        "certificate_sha256": "7d49579202466c1aff0d920a0e3c599fdb762c8ec3fd1cc5d2fe4a11de005640",
    },
}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check(binary: Path | None = None) -> dict:
    rows = []
    for date in DATES:
        targets = []
        for variant in ("q5", "joined"):
            proof_bytes = (HERE / f"{date}-{variant}-proof.json").read_bytes()
            stderr_bytes = (HERE / f"{date}-{variant}-stderr.log").read_bytes()
            proof = json.loads(proof_bytes)
            audit(proof)
            if binary is not None:
                verified = subprocess.run(
                    [str(binary), "verify", str(HERE / f"{date}-{variant}-proof.json")],
                    capture_output=True, text=True, timeout=30, check=False,
                )
                if verified.returncode:
                    raise ValueError(f"native verification failed for {date} {variant}: {verified.stderr}")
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
        "schema": "ecdlp-participant/ss128-qfifth-full-benchmark/v1",
        "binary_sha256": BINARY_SHA256,
        "base_record_sha256": BASE_RECORD,
        "extensions": EXTENSIONS,
        "original_signed_curve_solves": len(rows),
        "independent_curve_signature_checks": True,
        "rows": rows,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path)
    args = parser.parse_args()
    try:
        observed = check(args.binary)
        saved = json.loads((HERE / "results.json").read_text(encoding="utf-8-sig"))
        if observed != saved:
            raise ValueError("archived results manifest differs from independent replay")
        print(json.dumps(observed, indent=2))
    except (KeyError, ValueError, OSError, subprocess.TimeoutExpired) as error:
        sys.exit(f"Audit failed: {error}")
