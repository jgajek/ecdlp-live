"""Audit complete signed SS-128 incremental-Gram versus scalar-Gram pairs."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-gram-incremental-2026-12-17"
EXPECTED = (
    ("2026-12-14", "baseline", 34801012),
    ("2026-12-14", "candidate", 34801012),
    ("2026-12-15", "candidate", 34829812),
    ("2026-12-15", "baseline", 34829812),
)
BINARIES = {
    "baseline": "cccc32aec06756ed2152d6c293e4cba7a3ce05e34cf758e4446bfd6f9d720731",
    "candidate": "ee65faf81b2c53ee3cca9bebe9bc46712b96eaf38333ae4117a6870a051fb23c",
}


def check(binary: Path) -> None:
    results = json.loads((EVIDENCE / "audited-results.json").read_text(encoding="utf-8-sig"))
    if len(results) != len(EXPECTED):
        raise ValueError("expected four complete signed solves")
    by_date: dict[str, dict[str, dict]] = {}
    for result, (date, name, round_number) in zip(results, EXPECTED, strict=True):
        if (result["date"], result["name"], result["binary_sha256"]) != (
            date, name, BINARIES[name]
        ) or result["wall_ms"] <= result["compute_ms"] or result["compute_ms"] <= 0:
            raise ValueError(f"{date} {name}: case identity or timing mismatch")
        stem = f"{date}-{name}"
        proof_path = EVIDENCE / f"{stem}.json"
        proof_bytes = proof_path.read_bytes()
        proof = json.loads(proof_bytes)
        original = json.loads(
            (ROOT / f"docs/benchmarks/ss128-nfs-{date}/proof.json").read_text(encoding="utf-8-sig")
        )
        if hashlib.sha256(proof_bytes).hexdigest() != result["proof_sha256"]:
            raise ValueError(f"{stem}: proof digest changed")
        for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
            if proof[field] != original[field]:
                raise ValueError(f"{stem}: signed target differs on {field}")
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"], proof["compute_ms"]) != (
            "ss-128", "jgajek", round_number, result["compute_ms"]
        ):
            raise ValueError(f"{stem}: proof identity or compute clock changed")
        lines = (EVIDENCE / f"{stem}.stderr.log").read_text(encoding="utf-8").splitlines()
        telemetry = [json.loads(line.removeprefix("Curve-log search: "))
                     for line in lines if line.startswith("Curve-log search: ")]
        if len(telemetry) != 1 or telemetry[0]["trials"] != result["trials"] or (
            not re.fullmatch(r"[0-9a-f]{64}", telemetry[0]["field_logs_sha256"])
        ) or result["trials"][0] != 0 or result["trials"][1] <= 0:
            raise ValueError(f"{stem}: target-search telemetry mismatch")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(proof_path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{stem}: native verification failed: {verified.stderr}")
        by_date.setdefault(date, {})[name] = result
    for date, pair in by_date.items():
        if set(pair) != {"baseline", "candidate"}:
            raise ValueError(f"{date}: incomplete method pair")
        baseline, candidate = pair["baseline"], pair["candidate"]
        if not (0.9 <= candidate["trials"][1] / baseline["trials"][1] <= 1.1):
            raise ValueError(f"{date}: trial counts diverged too far for this comparison")
        before = baseline["trials"][1] / baseline["compute_ms"]
        after = candidate["trials"][1] / candidate["compute_ms"]
        print(f"{date}: complete signed solves audited; candidate trial rate {after / before - 1:+.3%}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
