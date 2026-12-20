"""Audit six signed SS-128 solves comparing P-cores and all workstation cores."""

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
EVIDENCE = ROOT / "docs/benchmarks/ss128-allcore-affinity-2026-12-20"
ARCHIVE_SHA256 = "152f05541a9abe835ad614a31c3b353d57545d474e02215ecabcdaa90d9c6e23"
BINARY_SHA256 = "f0bf6718ef403adde9fb18bcd99a22fa1f6e429f4da387e35ca71128464ec328"
LOGS_SHA256 = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
FOREST_SHA256 = "4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f"
GENERATOR_SHA256 = "23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b"
RUN_ORDER = (
    ("2026-12-19", "p16", 34945012, 16, "0x0000ffff"),
    ("2026-12-19", "physical24", 34945012, 24, "0xffff5555"),
    ("2026-12-19", "all32", 34945012, 32, "0xffffffff"),
    ("2026-12-20", "all32", 34973812, 32, "0xffffffff"),
    ("2026-12-20", "physical24", 34973812, 24, "0xffff5555"),
    ("2026-12-20", "p16", 34973812, 16, "0x0000ffff"),
)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check(binary: Path) -> dict:
    archive_path = EVIDENCE / "signed-evidence.tar.gz"
    if sha256(archive_path.read_bytes()) != ARCHIVE_SHA256:
        raise ValueError("signed evidence archive SHA-256 mismatch")
    report = json.loads((EVIDENCE / "results.json").read_text(encoding="utf-8"))
    if (
        report["schema"] != "ecdlp-participant/benchmark/ss128-allcore-affinity-v1"
        or report["archive_sha256"] != ARCHIVE_SHA256
        or report["binary_sha256"] != BINARY_SHA256
        or report["field_logs_sha256"] != LOGS_SHA256
        or report["run_order"] != [[date, variant] for date, variant, *_ in RUN_ORDER]
        or len(report["entries"]) != len(RUN_ORDER)
    ):
        raise ValueError("benchmark manifest metadata mismatch")
    core_masks = [int(mask, 16) for mask in report["processor_core_masks"]]
    if core_masks != [3 << (2 * i) for i in range(8)] + [1 << i for i in range(16, 32)]:
        raise ValueError("workstation physical-core topology mismatch")
    pcore_mask = 0xFFFF
    physical_mask = 0xFFFF5555
    all_mask = 0xFFFFFFFF
    if (
        sum(bool(mask & 0x5555) for mask in core_masks) != 8
        or physical_mask != sum(mask & 0x5555 for mask in core_masks) + sum(core_masks[8:])
        or pcore_mask != sum(core_masks[:8])
        or all_mask != sum(core_masks)
    ):
        raise ValueError("affinity masks do not match measured CPU topology")

    entries = {(item["date"], item["variant"]): item for item in report["entries"]}
    if set(entries) != {(date, variant) for date, variant, *_ in RUN_ORDER}:
        raise ValueError("missing or unexpected signed solve")
    expected_paths = {"run.ps1", "common/forest.json", "common/generator.json"}
    for date, variant, *_ in RUN_ORDER:
        expected_paths.update(
            f"{date}/{variant}/{name}"
            for name in ("proof.json", "solve.stdout.log", "solve.stderr.log", "result.json")
        )
    targets = {}
    rates = {}
    previous_completed = None
    with tarfile.open(archive_path, "r:gz") as archive, tempfile.TemporaryDirectory() as tmp:
        members = {member.name: member for member in archive.getmembers()}
        if (
            len(members) != len(archive.getmembers())
            or set(members) != expected_paths
            or set(report["files"]) != expected_paths
            or any(not member.isfile() for member in members.values())
        ):
            raise ValueError("evidence archive member set mismatch")
        payloads = {}
        for name, member in members.items():
            payload = archive.extractfile(member).read()
            if sha256(payload) != report["files"][name]:
                raise ValueError(f"{name}: SHA-256 mismatch")
            payloads[name] = payload
        if (
            report["files"]["common/forest.json"] != FOREST_SHA256
            or report["files"]["common/generator.json"] != GENERATOR_SHA256
            or report["runner_sha256"] != report["files"]["run.ps1"]
        ):
            raise ValueError("public precomputation or runner identity changed")
        runner = payloads["run.ps1"].decode("utf-8-sig")
        if (
            "--preload-field-logs" not in runner
            or "--beacon-wait-seconds" not in runner
            or "field-results\\generator.json" not in runner
            or "Get-FileHash" not in runner
        ):
            raise ValueError("runner does not bind certified precomputation and signed beacon")

        proof_path = Path(tmp) / "proof.json"
        for date, variant, round_number, threads, mask in RUN_ORDER:
            prefix = f"{date}/{variant}/"
            entry = entries[date, variant]
            proof_bytes = payloads[prefix + "proof.json"]
            proof = json.loads(proof_bytes)
            stdout = payloads[prefix + "solve.stdout.log"].decode("utf-8-sig")
            stderr = payloads[prefix + "solve.stderr.log"].decode("utf-8-sig")
            result = json.loads(payloads[prefix + "result.json"])
            log_match = re.search(r"Curve-log search: (\{.*\})", stderr)
            time_match = re.search(
                r"\(([0-9.]+)s, including certified precomputation replay\)", stdout
            )
            if not log_match or not time_match or "Verified beacon" not in stderr:
                raise ValueError(f"{prefix}: process logs incomplete")
            search = json.loads(log_match.group(1))
            trials = int(search["trials"][1])
            ms = int(proof["compute_ms"])
            started = datetime.fromisoformat(result["started_utc"])
            completed = datetime.fromisoformat(result["completed_utc"])
            if (
                search["field_logs_sha256"] != LOGS_SHA256
                or search["trials"] != [0, trials]
                or float(time_match.group(1)) != ms / 1000
                or (completed - started).total_seconds() <= ms / 1000 + 60
                or (previous_completed is not None and started < previous_completed)
                or proof["schema"] != "ecdlp-participant/proof/v1"
                or proof["curve_id"] != "ss-128"
                or proof["handle"] != "jgajek"
                or proof["beacon"]["round"] != round_number
                or proof["threads"] != threads
                or entry["round"] != round_number
                or entry["threads"] != threads
                or entry["affinity_mask"] != mask
                or entry["post_beacon_proof_ms"] != ms
                or entry["target_trials"] != trials
                or entry["trials_per_second"] != round(trials / (ms / 1000), 1)
                or entry["proof_sha256"] != report["files"][prefix + "proof.json"]
                or result["date"] != date
                or result["variant"] != variant
                or result["threads"] != threads
                or result["affinity_mask"] != mask
                or result["forest_sha256"] != FOREST_SHA256
                or result["generator_sha256"] != GENERATOR_SHA256
                or result["proof_sha256"] != entry["proof_sha256"]
            ):
                raise ValueError(f"{prefix}: target, method, timing or order mismatch")
            previous_completed = completed
            signed = tuple(
                json.dumps(proof[field], sort_keys=True)
                for field in ("beacon", "public_key_compressed", "message", "signature_hex")
            )
            if date in targets and targets[date] != signed:
                raise ValueError(f"{date}: variants solved different signed targets")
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
        raise ValueError("two daily targets are not distinct")
    gains = {
        date: {
            variant: round(100 * (rates[date, variant] / rates[date, "p16"] - 1), 3)
            for variant in ("physical24", "all32")
        }
        for date in ("2026-12-19", "2026-12-20")
    }
    if gains != report["rate_gain_vs_p16_percent"]:
        raise ValueError("reported relative rate does not match signed solves")
    return {"verified_signed_proofs": len(RUN_ORDER), "rate_gain_vs_p16_percent": gains}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(check(args.binary), indent=2))
