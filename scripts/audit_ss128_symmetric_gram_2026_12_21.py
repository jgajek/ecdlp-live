"""Audit signed SS-128 symmetric-Gram versus baseline complete solves."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-symmetric-gram-2026-12-21"
BINARY_SHA256 = "1abf9b4f5edfdaaa2201a85182f753af9425cf5b203ccfd5908aaa75ea90f1e1"
FOREST_SHA256 = "4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f"
LOGS_SHA256 = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"


def check(binary: Path) -> None:
    for date in ("2026-12-20", "2026-12-21"):
        original = json.loads((EVIDENCE / f"{date}-original-proof.json").read_text(encoding="utf-8-sig"))
        audit(original)
        results = {}
        for variant in ("baseline", "symmetric"):
            stem = f"{date}-{variant}"
            result = json.loads((EVIDENCE / f"{stem}-result.json").read_text(encoding="utf-8-sig"))
            proof_bytes = (EVIDENCE / f"{stem}-proof.json").read_bytes()
            proof = json.loads(proof_bytes)
            lines = (EVIDENCE / f"{stem}-solve.stderr.log").read_text(encoding="utf-8").splitlines()
            search = [json.loads(line.removeprefix("Curve-log search: "))
                      for line in lines if line.startswith("Curve-log search: ")]
            phase = [json.loads(line.removeprefix("Quartic phase profile: "))
                     for line in lines if line.startswith("Quartic phase profile: ")]
            if (result["date"], result["variant"], result["symmetric_gram"]) != (
                date, variant, "1" if variant == "symmetric" else "0"
            ):
                raise ValueError(f"{stem}: wrong variant")
            if (result["binary_sha256"], result["forest_sha256"], result["field_logs_sha256"]) != (
                BINARY_SHA256, FOREST_SHA256, LOGS_SHA256
            ):
                raise ValueError(f"{stem}: wrong binary, forest, or certified logs")
            if hashlib.sha256(proof_bytes).hexdigest() != result["proof_sha256"]:
                raise ValueError(f"{stem}: proof digest changed")
            if (proof["curve_id"], proof["handle"], proof["compute_ms"]) != (
                "ss-128", "jgajek", result["compute_ms"]
            ) or result["threads"] != 16 or result["affinity_mask"] != "0x0000ffff":
                raise ValueError(f"{stem}: solve identity or placement changed")
            for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
                if proof[field] != original[field]:
                    raise ValueError(f"{stem}: original signed target differs on {field}")
            if len(search) != 1 or len(phase) != 1 or (
                search[0]["trials"] != result["trials"] or
                search[0]["field_logs_sha256"] != LOGS_SHA256 or
                phase[0] != result["phase"] or
                result["trials"][0] != 0 or result["trials"][1] <= 0
            ):
                raise ValueError(f"{stem}: search telemetry changed")
            audit(proof)
            verified = subprocess.run(
                [str(binary), "verify", str(EVIDENCE / f"{stem}-proof.json")],
                capture_output=True, text=True, timeout=30, check=False,
            )
            if verified.returncode:
                raise ValueError(f"{stem}: native verification failed: {verified.stderr}")
            results[variant] = result
        baseline, symmetric = results["baseline"], results["symmetric"]
        rate_before = baseline["trials"][1] / baseline["compute_ms"]
        rate_after = symmetric["trials"][1] / symmetric["compute_ms"]
        basis_before = baseline["phase"]["basis_ns"] / baseline["trials"][1]
        basis_after = symmetric["phase"]["basis_ns"] / symmetric["trials"][1]
        print(f"{date}: two original signed solves audited; "
              f"symmetric trial rate {rate_after / rate_before - 1:+.3%}; "
              f"basis cost per trial {basis_after / basis_before - 1:+.3%}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary.resolve())
