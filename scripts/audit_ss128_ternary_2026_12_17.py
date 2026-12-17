"""Audit matched, complete signed SS-128 ternary-lift workstation solves."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-ternary-2026-12-17"
EXPECTED = (
    ("2026-12-17", "candidate", 34887412),
    ("2026-12-17", "baseline", 34887412),
    ("2026-12-15", "baseline", 34829812),
    ("2026-12-15", "candidate", 34829812),
)
BINARIES = {
    "baseline": "06d6a3dcc15884fdf0f7ac54bfe130e749164ea4a7317c6e6ac2dcc5a9864366",
    "candidate": "80ad88b50fbf76325c746f71a2b862124fb32e40dd08efdd6e92f66e5548fdf2",
}
ORIGINALS = {
    "2026-12-17": ROOT / "docs/benchmarks/daily-2026-12-17/ss-128-34887412-jgajek.json",
    "2026-12-15": ROOT / "docs/benchmarks/ss128-nfs-2026-12-15/proof.json",
}


def check(binary: Path) -> None:
    results = json.loads((EVIDENCE / "audited-results.json").read_text(encoding="utf-8-sig"))
    if len(results) != len(EXPECTED):
        raise ValueError("expected four complete signed solves")
    pairs: dict[str, dict[str, dict]] = {}
    for result, (date, name, round_number) in zip(results, EXPECTED, strict=True):
        if (result["date"], result["name"], result["binary_sha256"]) != (
            date, name, BINARIES[name]
        ) or not 0 < result["compute_ms"] < result["wall_ms"]:
            raise ValueError(f"{date} {name}: case identity or timing mismatch")
        stem = f"{date}-{name}"
        proof_path = EVIDENCE / f"{stem}.json"
        proof_bytes = proof_path.read_bytes()
        proof = json.loads(proof_bytes)
        original = json.loads(ORIGINALS[date].read_text(encoding="utf-8-sig"))
        if hashlib.sha256(proof_bytes).hexdigest() != result["proof_sha256"]:
            raise ValueError(f"{stem}: proof hash mismatch")
        for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
            if proof[field] != original[field]:
                raise ValueError(f"{stem}: differs from original signed target on {field}")
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"], proof["compute_ms"]) != (
            "ss-128", "jgajek", round_number, result["compute_ms"]
        ):
            raise ValueError(f"{stem}: proof identity or compute time mismatch")
        lines = (EVIDENCE / f"{stem}.stderr.log").read_text(encoding="utf-8").splitlines()
        telemetry = [
            json.loads(line.removeprefix("Curve-log search: "))
            for line in lines if line.startswith("Curve-log search: ")
        ]
        if len(telemetry) != 1 or telemetry[0]["trials"] != result["trials"] or (
            not re.fullmatch(r"[0-9a-f]{64}", telemetry[0]["field_logs_sha256"])
        ) or result["trials"][0] != 0 or result["trials"][1] <= 0:
            raise ValueError(f"{stem}: search telemetry mismatch")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(proof_path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{stem}: native verification failed: {verified.stderr}")
        pairs.setdefault(date, {})[name] = result
    for date, pair in pairs.items():
        if set(pair) != {"baseline", "candidate"}:
            raise ValueError(f"{date}: incomplete method pair")
        baseline, candidate = pair["baseline"], pair["candidate"]
        if (baseline["public_key"], baseline["message"], baseline["signature"]) != (
            candidate["public_key"], candidate["message"], candidate["signature"]
        ):
            raise ValueError(f"{date}: paired signed target mismatch")
        before = baseline["trials"][1] / baseline["compute_ms"]
        after = candidate["trials"][1] / candidate["compute_ms"]
        print(
            f"{date}: paired signed proofs audited; candidate trial rate {after / before - 1:+.3%}; "
            f"target compute {candidate['compute_ms'] / baseline['compute_ms'] - 1:+.3%}"
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
