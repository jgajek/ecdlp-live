"""Audit the second signed ECDLP-80 rho/precomputed comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit, require


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ecdlp80-precomp-second-target-2026-12-24"
DAILY = ROOT / "docs/benchmarks/daily-2026-12-24/daily/ecdlp-80-35089012-jgajek.json"
BUNDLE = ROOT / "docs/benchmarks/daily-2026-12-24/published-bundles/3926.json"
HASHES = {
    "prepared-proof.json": "9472718398f41dd5cd16b47e42dd04ffbdce0e8e446a2ac05351490c4187c051",
    "solve.stderr.log": "8050b28786405e39a8a57bbb3dd07e683cfecfc3a8d74d1921e730f3732772ef",
    "solve.stdout.log": "48ae0d97983762e995bf998da1306fb1a0986fe18c994ccb34a715dc5406d118",
}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    binary = parser.parse_args().binary.resolve()
    for name, expected in HASHES.items():
        actual = hashlib.sha256((EVIDENCE / name).read_bytes()).hexdigest()
        require(actual == expected, f"archived {name} changed")

    result = json.loads((EVIDENCE / "solve.stdout.log").read_text(encoding="utf-8"))
    prepared_path = EVIDENCE / "prepared-proof.json"
    prepared = json.loads(prepared_path.read_text(encoding="utf-8"))
    daily = json.loads(DAILY.read_text(encoding="utf-8"))
    bundle = json.loads(BUNDLE.read_text(encoding="utf-8"))
    published = bundle["proof"]
    require(result["curve"] == prepared["curve_id"] == daily["curve_id"] == "ecdlp-80",
            "wrong curve")
    require(result["round"] == prepared["beacon"]["round"] ==
            daily["beacon"]["round"] == bundle["drand"]["round"] == 35089012,
            "wrong round")
    require(result["cache_loaded"] and result["table_reused"] and not result["submitted"],
            "public table was not reused for an unsubmitted solve")
    require(result["stored_endpoints"] == 805306368 and
            result["table_slots"] == 1073741824 and
            result["table_fill_percent"] == 75, "wrong table geometry")
    require(abs(result["online_complete_seconds"] * 1000 - prepared["compute_ms"]) < 100,
            "online timer and proof compute time disagree")
    require("Verified and loaded public generator table" in
            (EVIDENCE / "solve.stderr.log").read_text(encoding="utf-8"),
            "cache reload missing from process log")
    for key in ("handle", "public_key_compressed", "signature_hex"):
        require(prepared[key] == daily[key], f"signed {key} differs from accepted daily proof")
    require(prepared["beacon"] == daily["beacon"] and
            prepared["message"] == daily["message"], "signed target differs")
    require(published["id"] == 3926 and published["signatureHex"] ==
            prepared["signature_hex"] and published["computeMsSelfReported"] ==
            daily["compute_ms"], "accepted site proof differs")
    for path, proof in ((prepared_path, prepared), (DAILY, daily)):
        audit(proof)
        subprocess.run([str(binary), "verify", str(path)],
                       check=True, capture_output=True)
    print(f"ECDLP-80 signed pair: prepared {prepared['compute_ms']} ms, "
          f"daily rho {daily['compute_ms']} ms; both proofs independently verified")


if __name__ == "__main__":
    main()
