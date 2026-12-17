"""Audit December 17 accepted proofs and signed 36-bit CUDA replays."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/daily-2026-12-17"
IDS = {
    "ecdlp-36": 3490,
    "ss-36": 3491,
    "ecdlp-52": 3479,
    "ss-52": 3482,
    "ecdlp-64": 3484,
    "ss-68": 3485,
    "ecdlp-80": 3487,
    "ss-128": 3488,
}


def check(binary: Path) -> None:
    record = json.loads((EVIDENCE / "audited-results.json").read_text(encoding="utf-8"))
    if (record["utc_date"], record["round"], record["handle"],
            len(record["results"])) != ("2026-12-17", 34887412, "jgajek", 8):
        raise ValueError("unexpected daily result identity")
    if {row["curve"]: row["site_proof_id"] for row in record["results"]} != IDS:
        raise ValueError("missing or duplicated site-accepted curve")
    beacons = []
    accepted_proofs = {}
    for row in record["results"]:
        curve = row["curve"]
        proof_path = EVIDENCE / row["proof"]
        receipt_path = EVIDENCE / row["receipt"]
        if proof_path.name != f"{curve}-34887412-jgajek.json" or (
            receipt_path.name != f"{curve}-receipt.json"
        ):
            raise ValueError(f"{curve}: unexpected evidence path")
        proof_bytes, receipt_bytes = proof_path.read_bytes(), receipt_path.read_bytes()
        if hashlib.sha256(proof_bytes).hexdigest() != row["proof_sha256"] or (
            hashlib.sha256(receipt_bytes).hexdigest() != row["receipt_sha256"]
        ):
            raise ValueError(f"{curve}: evidence hash changed")
        proof, receipt = json.loads(proof_bytes), json.loads(receipt_bytes)
        accepted_proofs[curve] = proof
        beacons.append(proof["beacon"])
        if (proof["curve_id"], proof["handle"], proof["beacon"]["round"],
                proof["compute_ms"]) != (
                curve, "jgajek", 34887412, row["native_compute_ms"]
        ):
            raise ValueError(f"{curve}: proof identity or compute clock changed")
        sub = receipt["submission"]
        if not receipt["ok"] or (
            sub["id"], sub["curveId"], sub["handle"], sub["round"],
            sub["signatureHex"], sub["publicKeyHex"], sub["computeMs"], sub["solveMs"]
        ) != (
            IDS[curve], curve, "jgajek", 34887412,
            proof["signature_hex"], proof["public_key_compressed"],
            row["native_compute_ms"], row["site_solve_ms"]
        ) or sub["utcDate"] != "2026-12-17" or sub["solveMs"] <= 0:
            raise ValueError(f"{curve}: site receipt differs from proof")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(proof_path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{curve}: native verification failed: {verified.stderr}")
    if any(beacon != beacons[0] for beacon in beacons[1:]):
        raise ValueError("eight curves used different signed beacons")
    for curve, expected_ms, expected_hash in (
        ("ecdlp-36", 274, "5f02dd650f7c422adb923d560d786cd812f8942c930dfca30bb132fdf2139e26"),
        ("ss-36", 258, "6256b9f5572444e2299ad694095ddd2466d2e807a61c5774d3dacef4c35c640f"),
    ):
        path = EVIDENCE / f"{curve}-cuda-dp5-replay.json"
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != expected_hash:
            raise ValueError(f"{curve}: CUDA replay proof hash changed")
        proof = json.loads(data)
        accepted = accepted_proofs[curve]
        if (proof["curve_id"], proof["handle"], proof["compute_ms"],
                proof["engine_revision"]) != (
                curve, "jgajek", expected_ms,
                "07a74e0560607149c665a9707ae038b182574a82+cuda-mont96-v2"
        ) or any(proof[field] != accepted[field] for field in (
            "beacon", "public_key_compressed", "message", "signature_hex"
        )):
            raise ValueError(f"{curve}: CUDA replay differs from the accepted signed target")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{curve}: CUDA replay native verification failed: {verified.stderr}")
    capacity = json.loads((EVIDENCE / "cuda-capacity-replay-results.json").read_text(encoding="utf-8"))
    if (capacity["schema"], capacity["date"], capacity["round"], capacity["handle"],
            capacity["binary_sha256"], capacity["beacon_sha256"], capacity["backend"],
            capacity["gpu_kernel"], capacity["gpu_threads"], capacity["dp_bits"],
            capacity["max_seconds"], capacity["max_points"], capacity["submitted"],
            len(capacity["results"])) != (
            "ecdlp-participant/cuda-capacity-signed-replay/v1", "2026-12-17", 34887412,
            "jgajek", "4cb533cc6ef0b92fe99264922da697cc417ef67ef0e46e24542a310c29dfbcee",
            "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080",
            "cuda", "l2", 131072, 4, 120, 500000, False, 2
    ):
        raise ValueError("CUDA capacity replay settings changed")
    expected_capacity = {
        "ecdlp-36": (310, "6d6ba50cbebf27c9cdded6e383077a4d09f886ceab38964bce695ef867b4d578"),
        "ss-36": (339, "c608ab6eb3735004138c3a725eea89d532f4f3a5fc6b0733a1470bb228990f83"),
    }
    if {row["curve"] for row in capacity["results"]} != set(expected_capacity):
        raise ValueError("CUDA capacity replay curves changed")
    for row in capacity["results"]:
        curve = row["curve"]
        expected_ms, expected_hash = expected_capacity[curve]
        path = EVIDENCE / row["proof"]
        if path.name != f"{curve}-cuda-capacity-replay.json":
            raise ValueError(f"{curve}: CUDA capacity replay path changed")
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != expected_hash or row["proof_sha256"] != expected_hash:
            raise ValueError(f"{curve}: CUDA capacity replay proof hash changed")
        proof = json.loads(data)
        accepted = accepted_proofs[curve]
        if (proof["curve_id"], proof["handle"], proof["compute_ms"],
                proof["engine_revision"], row["native_compute_ms"]) != (
                curve, "jgajek", expected_ms,
                "07a74e0560607149c665a9707ae038b182574a82+cuda-mont96-v2",
                expected_ms
        ) or row["wall_seconds"] <= 0 or any(proof[field] != accepted[field] for field in (
            "beacon", "public_key_compressed", "message", "signature_hex"
        )) or not row["native_verified"] or not row["independent_ecdsa_verified"]:
            raise ValueError(f"{curve}: CUDA capacity replay differs from accepted signed target")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{curve}: CUDA capacity replay native verification failed: {verified.stderr}")
    tagged = json.loads((EVIDENCE / "cuda-v0750-release-replay-results.json").read_text(encoding="utf-8"))
    if (tagged["schema"], tagged["date"], tagged["round"], tagged["handle"],
            tagged["tag"], tagged["source_commit"], tagged["archive"],
            tagged["archive_sha256"], tagged["binary_sha256"], tagged["beacon_sha256"],
            tagged["hardware"], tagged["backend"], tagged["gpu_kernel"],
            tagged["gpu_threads"], tagged["dp_bits"], tagged["max_seconds"],
            tagged["max_points"], tagged["cuda_check"], tagged["submitted"],
            len(tagged["results"])) != (
            "ecdlp-participant/cuda-tagged-release-signed-replay/v1", "2026-12-17",
            34887412, "jgajek", "v0.7.50",
            "c085837c93e4f8fe8a13b47447dca9ea8e3ecec3",
            "ecdlp-participant-v0.7.50-x86_64-pc-windows-msvc-cuda.zip",
            "e96d31721654babc8acda6374be6fa4a0090beb1b30c744896bcd71b4e31caba",
            "86ed7afc9714cbad62adf0085835a55cc913f1b92f6f485088f71966f4ddee7c",
            "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080",
            "Windows 11 x64, Intel Core i9-14900K, NVIDIA RTX 4090",
            "cuda", "l2", 131072, 4, 120, 500000,
            "passed for all nine supported CUDA curves", False, 2
    ):
        raise ValueError("tagged CUDA release replay settings changed")
    expected_tagged = {
        "ecdlp-36": (276, "08557ae38518cdc11a35e4ce5d2549ca5c499dc15618b548cc0aa2f3a83e6209"),
        "ss-36": (263, "703ebd0329ca017181d2a7e26221c3f0d800b5914670de5987b201e1fb59facd"),
    }
    if {row["curve"] for row in tagged["results"]} != set(expected_tagged):
        raise ValueError("tagged CUDA release replay curves changed")
    for row in tagged["results"]:
        curve = row["curve"]
        expected_ms, expected_hash = expected_tagged[curve]
        path = EVIDENCE / row["proof"]
        if path.name != f"{curve}-cuda-v0750-replay.json":
            raise ValueError(f"{curve}: tagged CUDA replay path changed")
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != expected_hash or row["proof_sha256"] != expected_hash:
            raise ValueError(f"{curve}: tagged CUDA replay proof hash changed")
        proof = json.loads(data)
        accepted = accepted_proofs[curve]
        if (proof["curve_id"], proof["handle"], proof["compute_ms"],
                proof["engine_revision"], row["native_compute_ms"]) != (
                curve, "jgajek", expected_ms,
                "07a74e0560607149c665a9707ae038b182574a82+cuda-mont96-v2",
                expected_ms
        ) or row["wall_seconds"] <= 0 or any(proof[field] != accepted[field] for field in (
            "beacon", "public_key_compressed", "message", "signature_hex"
        )) or not row["native_verified"] or not row["independent_ecdsa_verified"]:
            raise ValueError(f"{curve}: tagged CUDA replay differs from accepted signed target")
        audit(proof)
        verified = subprocess.run(
            [str(binary), "verify", str(path)],
            capture_output=True, text=True, timeout=30, check=False,
        )
        if verified.returncode:
            raise ValueError(f"{curve}: tagged CUDA replay native verification failed: {verified.stderr}")
    cpu80_dir = EVIDENCE / "cpu80-baseline"
    cpu80_result_bytes = (cpu80_dir / "results.json").read_bytes()
    if hashlib.sha256(cpu80_result_bytes).hexdigest() != (
            "e28455918d3e1eb9150e37b51ffce56ba5fd748e86344ad75075c10ff75a4687"
    ):
        raise ValueError("ECDLP-80 CPU baseline result file changed")
    cpu80 = json.loads(cpu80_result_bytes.decode("utf-8-sig"))
    cpu80_path = cpu80_dir / "proof.json"
    cpu80_data = cpu80_path.read_bytes()
    cpu80_hash = "137cde860463b09cd07952c75379f7b2dd8c51b57c115d0c07b8e6be0e17eb73"
    if (cpu80["schema"], cpu80["binary_version"], cpu80["binary_sha256"],
            cpu80["date"], cpu80["round"], cpu80["curve"], cpu80["backend"],
            cpu80["threads"], cpu80["seconds_budget"], cpu80["handle"],
            cpu80["beacon_sha256"], cpu80["status"], cpu80["proof"],
            cpu80["proof_sha256"], cpu80["reported_compute_ms"],
            cpu80["solve_wall_seconds"]) != (
            "ecdlp-participant/workstation-cpu-single-solve/v1", "ecdlp 0.7.45",
            "7b69c39bfd0823f4020883c9666489ffd2db9fe237288bc711fdc6d8799326e1",
            "2026-12-17", 34887412, "ecdlp-80", "word-seeded-negation",
            24, 18000, "jgajek",
            "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080",
            "verified-native", "proof.json", cpu80_hash, 16618568, 16618.6627614
    ) or hashlib.sha256(cpu80_data).hexdigest() != cpu80_hash:
        raise ValueError("ECDLP-80 CPU signed baseline metadata or proof hash changed")
    cpu80_proof = json.loads(cpu80_data)
    accepted80 = accepted_proofs["ecdlp-80"]
    if (cpu80_proof["curve_id"], cpu80_proof["handle"],
            cpu80_proof["compute_ms"], cpu80_proof["total_ops"],
            cpu80_proof["threads"], cpu80_proof["engine_revision"]) != (
            "ecdlp-80", "jgajek", 16618568, 2318474977279, 24,
            "07a74e0560607149c665a9707ae038b182574a82+crandall-word-seeded-negation-v1"
    ) or any(cpu80_proof[field] != accepted80[field] for field in (
        "beacon", "public_key_compressed", "message", "signature_hex"
    )):
        raise ValueError("ECDLP-80 CPU baseline differs from the accepted signed target")
    audit(cpu80_proof)
    verified = subprocess.run(
        [str(binary), "verify", str(cpu80_path)],
        capture_output=True, text=True, timeout=30, check=False,
    )
    if verified.returncode:
        raise ValueError(f"ECDLP-80 CPU baseline native verification failed: {verified.stderr}")
    gpu = json.loads((EVIDENCE / "gpu-status.json").read_text(encoding="utf-8"))
    for curve in ("ecdlp-36", "ss-36"):
        failed = next(job for job in gpu["jobs"] if job["curve"] == curve)
        log = (EVIDENCE / f"{curve}-gpu-failure.stderr.log").read_text(encoding="utf-8")
        submitted = (EVIDENCE / f"{curve}-submit.stdout.log").read_text(encoding="utf-8")
        if failed["status"] != "stopped" or (
            "GPU distinguished-point buffer overflow" not in failed["error"]
        ) or "GPU distinguished-point buffer overflow" not in log or (
            f'"curveId":"{curve}"' not in submitted or "Accepted:" not in submitted
        ):
            raise ValueError(f"{curve}: CPU rescue history changed")
    print("Eight December 17 accepted proofs, six CUDA replays and one CPU-80 replay passed native and independent audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
