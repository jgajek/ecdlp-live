"""Audit complete signed RTX 4090 CUDA BSGS stream-comparison solves."""

import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import tarfile
import tempfile

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda-bsgs-streams-2026-12-20"
ARCHIVE_SHA256 = "2702f670d1b0403f7f67e25508b930c4d58d67f5f105cb790206719aeda495be"
CURVES = ("ecdlp-36", "ecdlp-52", "ss-36", "ss-52")
BINARY_SHA256 = {
    "baseline_v0.7.67": "b0b66994cb16e2c4809668955eb48ecc230f463a133ec15fdb390f5e2ca14a8e",
    "candidate_dedicated_streams": "edfcf9df1f266dd5f79c729919d56b66df88955a4f607dbaf3786eac0fad5f29",
    "priority_ss36": "2bba6c5085969603d15dc6f6dd1145527e65efe60b887e5f1a9bc241caf148ae",
}
EXPECTED_MEDIANS = {
    "baseline": (5.894, 39.410, 6.973, 51.364, 51.436),
    "candidate": (10.870, 41.242, 5.909, 51.195, 51.195),
    "priority": (11.179, 38.865, 6.660, 50.934, 50.934),
}


def check(binary: Path) -> dict:
    archive_path = EVIDENCE / "signed-evidence.tar.gz"
    archive_bytes = archive_path.read_bytes()
    if hashlib.sha256(archive_bytes).hexdigest() != ARCHIVE_SHA256:
        raise ValueError("signed evidence archive SHA-256 mismatch")
    manifest = json.loads((EVIDENCE / "results.json").read_text(encoding="utf-8"))
    if (
        manifest["evidence_archive_sha256"] != ARCHIVE_SHA256
        or manifest["binary_sha256"] != BINARY_SHA256
        or manifest["round"] != 34973812
        or manifest["handle"] != "jgajek"
        or tuple(manifest["curves"]) != CURVES
        or len(manifest["entries"]) != 144
    ):
        raise ValueError("benchmark manifest metadata mismatch")

    expected_keys = {
        (variant, trial, curve)
        for trial in range(1, 15)
        for variant in (("baseline", "candidate", "priority") if trial == 1 or trial >= 8
                        else ("baseline", "candidate"))
        for curve in CURVES
    }
    actual_keys = {(e["variant"], e["trial"], e["curve"]) for e in manifest["entries"]}
    if actual_keys != expected_keys or len(actual_keys) != len(manifest["entries"]):
        raise ValueError("missing, duplicate, or unexpected signed solve")

    timings = {}
    signed = {}
    with tarfile.open(archive_path, "r:gz") as archive, tempfile.TemporaryDirectory() as tmp:
        members = {m.name: m for m in archive.getmembers()}
        expected_paths = {
            e[f"{kind}_path"] for e in manifest["entries"] for kind in ("proof", "outcome")
        }
        if set(members) != expected_paths or any(not m.isfile() for m in members.values()):
            raise ValueError("evidence archive member set mismatch")
        proof_path = Path(tmp) / "proof.json"
        for e in manifest["entries"]:
            payloads = {}
            for kind in ("proof", "outcome"):
                path = e[f"{kind}_path"]
                if path != f"{e['variant']}-{e['trial']}/{e['curve']}-34973812-jgajek" + (
                    ".json" if kind == "proof" else "-outcome.json"
                ):
                    raise ValueError(f"unexpected {kind} path: {path}")
                payload = archive.extractfile(members[path]).read()
                if hashlib.sha256(payload).hexdigest() != e[f"{kind}_sha256"]:
                    raise ValueError(f"{path}: SHA-256 mismatch")
                payloads[kind] = json.loads(payload)
                if kind == "proof":
                    proof_path.write_bytes(payload)
            proof, outcome = payloads["proof"], payloads["outcome"]
            curve = e["curve"]
            if (
                proof["curve_id"] != curve or proof["handle"] != "jgajek"
                or proof["beacon"]["round"] != 34973812
                or outcome["curve"] != curve or outcome["round"] != 34973812
                or outcome["status"] != "dry-run-verified"
                or outcome["backend"] != "cuda-bsgs"
                or outcome["error"] is not None or outcome["receipt"] is not None
                or outcome["submission_elapsed_seconds"] is not None
                or outcome["post_beacon_proof_seconds"] != e["post_beacon_proof_seconds"]
                or outcome["online_elapsed_seconds"] != e["online_elapsed_seconds"]
                or outcome["preparation_seconds"] != e["preparation_seconds"]
                or outcome["beacon_elapsed_seconds"] != e["beacon_elapsed_seconds"]
                or not 0 < outcome["post_beacon_proof_seconds"] <= outcome["online_elapsed_seconds"] < 1
            ):
                raise ValueError(f"{e['variant']}-{e['trial']}/{curve}: proof or timer mismatch")
            signature = tuple(
                json.dumps(proof[field], sort_keys=True)
                for field in ("beacon", "public_key_compressed", "message", "signature_hex")
            )
            if curve in signed and signed[curve] != signature:
                raise ValueError(f"{curve}: variants differ on signed target")
            signed[curve] = signature
            audit(proof)
            verified = subprocess.run(
                [str(binary), "verify", str(proof_path)],
                capture_output=True, text=True, timeout=30, check=False,
            )
            if verified.returncode:
                raise ValueError(f"{e['variant']}-{e['trial']}/{curve}: {verified.stderr}")
            timings[e["variant"], e["trial"], curve] = 1000 * e["post_beacon_proof_seconds"]

    medians = {}
    for variant, expected in EXPECTED_MEDIANS.items():
        values = [
            round(statistics.median(timings[variant, trial, curve] for trial in range(8, 15)), 3)
            for curve in CURVES
        ]
        values.append(round(statistics.median(
            max(timings[variant, trial, curve] for curve in CURVES)
            for trial in range(8, 15)
        ), 3))
        if tuple(values) != expected:
            raise ValueError(f"{variant}: reported median mismatch: {values}")
        medians[variant] = values
    return {"verified_signed_proofs": len(manifest["entries"]), "median_ms": medians}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(check(args.binary), indent=2))
