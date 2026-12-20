"""Audit matched original signed SS-128 P-core affinity comparisons."""

import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-pcore-affinity-2026-12-20"
ARCHIVE_SHA256 = "ba0fcd836aba4b4701011ad7e895837fc89c306a639e298ba0d60c28a245c18f"
BINARY_SHA256 = "f0bf6718ef403adde9fb18bcd99a22fa1f6e429f4da387e35ca71128464ec328"
LOGS_SHA256 = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
FOREST_SHA256 = "4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f"
GENERATOR_SHA256 = "23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b"
CASES = {
    ("2026-12-19", "p16"): (34945012, 16, "0x0000ffff", 7162, 1469923),
    ("2026-12-19", "p8-physical"): (34945012, 8, "0x00005555", 8115, 1460339),
    ("2026-12-20", "p16"): (34973812, 16, "0x0000ffff", 15090, 3125111),
    ("2026-12-20", "p8-physical"): (34973812, 8, "0x00005555", 16976, 3057799),
}


def check(binary: Path) -> dict:
    archive_path = EVIDENCE / "signed-evidence.tar.gz"
    archive_bytes = archive_path.read_bytes()
    if hashlib.sha256(archive_bytes).hexdigest() != ARCHIVE_SHA256:
        raise ValueError("signed evidence archive SHA-256 mismatch")
    report = json.loads((EVIDENCE / "results.json").read_text(encoding="utf-8"))
    if (
        report["schema"] != "ecdlp-participant/benchmark/ss128-pcore-affinity-v1"
        or report["archive_sha256"] != ARCHIVE_SHA256
        or report["binary_sha256"] != BINARY_SHA256
        or report["field_logs_sha256"] != LOGS_SHA256
        or report["topology_api"]
        != "GetLogicalProcessorInformation RelationProcessorCore on Windows x64"
        or len(report["entries"]) != 4
    ):
        raise ValueError("benchmark manifest metadata mismatch")
    core_masks = [int(mask, 16) for mask in report["processor_core_masks"]]
    if core_masks != [3 << (2 * i) for i in range(8)] + [1 << i for i in range(16, 32)]:
        raise ValueError("workstation physical-core topology changed")
    if any(mask & 0x5555 and (mask & 0x5555).bit_count() != 1 for mask in core_masks):
        raise ValueError("eight-worker affinity does not select one thread per P-core")
    entries = {(e["date"], e["variant"]): e for e in report["entries"]}
    if set(entries) != set(CASES):
        raise ValueError("missing or unexpected signed solve")

    targets = {}
    rates = {}
    expected_paths = {"common/forest.json", "common/generator.json"}
    for date in ("2026-12-19", "2026-12-20"):
        expected_paths.add(f"{date}/run.ps1")
        for variant in ("p16", "p8-physical"):
            expected_paths.update(
                f"{date}/{variant}/{name}"
                for name in ("proof.json", "solve.stdout.log", "solve.stderr.log", "result.json")
            )
    with tarfile.open(archive_path, "r:gz") as archive, tempfile.TemporaryDirectory() as tmp:
        members = {m.name: m for m in archive.getmembers()}
        if (
            len(members) != len(archive.getmembers())
            or set(members) != expected_paths
            or set(report["files"]) != expected_paths
            or any(not m.isfile() for m in members.values())
        ):
            raise ValueError("evidence archive member set mismatch")
        payloads = {}
        for name, member in members.items():
            payload = archive.extractfile(member).read()
            if hashlib.sha256(payload).hexdigest() != report["files"][name]:
                raise ValueError(f"{name}: SHA-256 mismatch")
            payloads[name] = payload
        if (
            report["files"]["common/forest.json"] != FOREST_SHA256
            or report["files"]["common/generator.json"] != GENERATOR_SHA256
        ):
            raise ValueError("public generator-only forest identity changed")

        proof_path = Path(tmp) / "proof.json"
        for (date, variant), (round_number, threads, mask, ms, trials) in CASES.items():
            prefix = f"{date}/{variant}/"
            entry = entries[date, variant]
            proof_bytes = payloads[prefix + "proof.json"]
            proof = json.loads(proof_bytes)
            stdout = payloads[prefix + "solve.stdout.log"].decode("utf-8-sig")
            stderr = payloads[prefix + "solve.stderr.log"].decode("utf-8-sig")
            result = json.loads(payloads[prefix + "result.json"])
            script = payloads[f"{date}/run.ps1"].decode("utf-8-sig")
            if "--preload-field-logs" not in script or "field-results\\generator.json" not in script:
                raise ValueError(f"{date}: preload or generator-only source missing from runner")
            log_match = re.search(r"Curve-log search: (\{.*\})", stderr)
            time_match = re.search(
                r"\(([0-9.]+)s, including certified precomputation replay\)", stdout
            )
            if not log_match or not time_match or "Verified beacon" not in stderr:
                raise ValueError(f"{prefix}: process logs incomplete")
            search = json.loads(log_match.group(1))
            full_process_seconds = (
                datetime.fromisoformat(result["completed_utc"])
                - datetime.fromisoformat(result["started_utc"])
            ).total_seconds()
            if (
                search["field_logs_sha256"] != LOGS_SHA256
                or search["trials"] != [0, trials]
                or float(time_match.group(1)) != ms / 1000
                or full_process_seconds <= ms / 1000 + 60
                or proof["schema"] != "ecdlp-participant/proof/v1"
                or proof["curve_id"] != "ss-128"
                or proof["handle"] != "jgajek"
                or proof["beacon"]["round"] != round_number
                or proof["threads"] != threads
                or proof["compute_ms"] != ms
                or entry["round"] != round_number
                or entry["threads"] != threads
                or entry["affinity_mask"] != mask
                or entry["post_beacon_proof_ms"] != ms
                or entry["target_trials"] != trials
                or result["variant"] != variant
                or result["threads"] != threads
                or result["affinity_mask"] != mask
                or result["forest_sha256"] != FOREST_SHA256
                or result["generator_sha256"] != GENERATOR_SHA256
                or result["proof_sha256"] != entry["proof_sha256"]
                or entry["proof_sha256"] != report["files"][prefix + "proof.json"]
                or entry["trials_per_second"] != round(trials / (ms / 1000), 1)
            ):
                raise ValueError(f"{prefix}: signed target, method or timer mismatch")
            signed = tuple(
                json.dumps(proof[field], sort_keys=True)
                for field in ("beacon", "public_key_compressed", "message", "signature_hex")
            )
            if date in targets and targets[date] != signed:
                raise ValueError(f"{date}: variants have different signed targets")
            targets[date] = signed
            audit(proof)
            proof_path.write_bytes(proof_bytes)
            verified = subprocess.run(
                [str(binary), "verify", str(proof_path)],
                capture_output=True, text=True, timeout=30, check=False,
            )
            if verified.returncode:
                raise ValueError(f"{prefix}: native verification failed: {verified.stderr}")
            rates[date, variant] = trials / (ms / 1000)
    if targets["2026-12-19"] == targets["2026-12-20"]:
        raise ValueError("the two signed daily targets are not distinct")
    gains = {
        date: round(100 * (rates[date, "p16"] / rates[date, "p8-physical"] - 1), 3)
        for date in ("2026-12-19", "2026-12-20")
    }
    if gains != {"2026-12-19": 14.05, "2026-12-20": 14.975}:
        raise ValueError(f"reported P-core affinity gain changed: {gains}")
    return {"verified_signed_proofs": len(CASES), "p16_rate_gain_percent": gains}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(check(args.binary), indent=2))
