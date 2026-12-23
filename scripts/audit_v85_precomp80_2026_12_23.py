"""Audit the released v0.7.85 prepared-table signed ECDLP-80 control."""

import hashlib
import json
import os
import subprocess
from pathlib import Path

from audit_ecdsa import audit, require


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs" / "benchmarks" / "v85-precomp80-2026-12-23"
BASELINE = (ROOT / "docs" / "benchmarks" / "daily-2026-12-23" / "daily"
            / "ecdlp-80-35060212-jgajek.json")
EXE = ROOT / "target" / "release" / ("ecdlp.exe" if os.name == "nt" else "ecdlp")
HASHES = {
    "prepare.stderr.log": "f7724388ff96cde1f6410f129e71e8e3c486c93c1671719b32d4ebb817e336c7",
    "prepare.stdout.log": "98e349428ecb6bf3f933df56d71ace9d17c70ae0fc2c02604581536bd2310cb2",
    "proof.json": "30a2e00b2f788a5c49d128eef8f434c0f025804071dc9af9a841b4565748c436",
    "solve.stderr.log": "8050b28786405e39a8a57bbb3dd07e683cfecfc3a8d74d1921e730f3732772ef",
    "solve.stdout.log": "47efef725e1d47f56a525a7f5525d7730677a2626e97c3eb96ec2a668206c51d",
}


def main():
    for name, expected in HASHES.items():
        actual = hashlib.sha256((EVIDENCE / name).read_bytes()).hexdigest()
        require(actual == expected, f"archived {name} changed")

    prep = json.loads((EVIDENCE / "prepare.stdout.log").read_text())
    solve = json.loads((EVIDENCE / "solve.stdout.log").read_text())
    proof = json.loads((EVIDENCE / "proof.json").read_text())
    original = json.loads(BASELINE.read_text())
    require(prep["curve"] == solve["curve"] == proof["curve_id"] == "ecdlp-80",
            "wrong curve")
    require(prep["cache_verified"] and not prep["cache_loaded"],
            "new public table was not built and verified")
    require(prep["stored_endpoints"] == solve["stored_endpoints"] == 805306368,
            "wrong table endpoint count")
    require(prep["table_slots"] == solve["table_slots"] == 1073741824
            and prep["dp_bits"] == 12 and prep["table_fill_percent"] == 75,
            "wrong table geometry")
    require(solve["cache_loaded"] and solve["table_reused"]
            and not solve["submitted"] and solve["round"] == 35060212,
            "signed solve did not reload the table")
    require(solve["online_complete_seconds"] > 108
            and solve["online_complete_seconds"] < 109,
            "unexpected online time")
    require("Verified and loaded public generator table" in
            (EVIDENCE / "solve.stderr.log").read_text(),
            "cache reload missing from process log")
    for key in ("curve_id", "handle", "public_key_compressed", "signature_hex"):
        require(proof[key] == original[key], f"signed {key} differs from accepted daily proof")
    require(proof["beacon"] == original["beacon"], "signed beacon differs")
    audit(proof)
    subprocess.run([str(EXE), "verify", str(EVIDENCE / "proof.json")],
                   check=True, capture_output=True)
    print("v0.7.85 ECDLP-80 signed public-table control passed independent audit")


if __name__ == "__main__":
    main()
