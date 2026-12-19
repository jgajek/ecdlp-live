"""Audit complete signed RTX CUDA negation-orbit comparisons."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda-negation-parity-2026-12-19"
BEACON_HASH = "67d51fee5692df331b82548b090495f3a1244be54789171f9ed511bdf196160d"
RELEASE_HASH = "4bc0b8148a8a771691293df3e016c5839e648a067d4e4f50b46f7b1c48ea7649"
CANDIDATE_HASH = "07781b11e221863a64b4a6dbf3d8f5b08030b518c9470717d8fc7c0a5158de35"
CORE = "07a74e0560607149c665a9707ae038b182574a82+cuda-mont96-v2"
V1_PLAN = (
    ("baseline-1", "2026121801", False, 21_311, 23_110_352_896,
     "f04dd10d236421a75f39a124ed64ef6e655926e87eabe4323671e158ceddf3b0"),
    ("orbit-1", "2026121801", True, 46_030, 35_827_482_624,
     "38a9e38fc87f74f4db524b1b1b0b5d480c8cb23d31bee2128d5e12037c1aa1f6"),
    ("orbit-2", "2026121802", True, 27_743, 18_446_286_848,
     "3f2a47f4a900ede0b7d4cd93cf9ed5a7886967183be34bdc314e75640dcd97eb"),
    ("baseline-2", "2026121802", False, 17_126, 15_636_103_168,
     "7913618286afc7b6ec5da2236b5fe805885a9e777bdeffc8938aa0a789ba2a4e"),
)
V2_PLAN = (
    ("released-1", "2026121801", "negation-orbit-v1", 46_044, 35_827_482_624,
     "4e8ea7232e12e4e13009bbe3ca8c93a76b5f98090f6f3656251ac2fc34f616e9"),
    ("parity-1", "2026121801", "negation-orbit-v2", 42_575, 32_824_360_960,
     "6f575662c5bdd82d471eaa80009ba91c4d559f41c6d3bdb0ba50b9cc398b0821"),
    ("parity-2", "2026121802", "negation-orbit-v2", 46_463, 36_540_514_304,
     "f44ec5fa5378973f8f5ef00d8771a8d826fc981afb35cee5acd94a4311a2c989"),
    ("released-2", "2026121802", "negation-orbit-v1", 27_830, 18_446_286_848,
     "735751273bf6bd36d9d91b3362c6792a69f08616da464a41acb814c75467b32c"),
)
DAY19_BEACON_HASH = "f00042e318cbecaab83bd48c6029c10b7aeb419164317c3edd03bab80115d512"
DAY19_PLAN = (
    ("released-1", "2026121901", "negation-orbit-v1", 13_954, 5_318_115_328,
     "2b525280e674e92b6f70a783f3f124ea3caaabe666181ca4e5226a548a1bee9e"),
    ("parity-1", "2026121901", "negation-orbit-v2", 40_969, 31_222_136_832,
     "12c18d28b9b93c08fe5aece5a206aa722030a33c805f435303da00bf4b8b2ba9"),
    ("parity-2", "2026121902", "negation-orbit-v2", 31_994, 22_648_979_456,
     "733a8c4a4d154473078e14e239c62233b82213dc21d975c659154d190b77a4b3"),
    ("released-2", "2026121902", "negation-orbit-v1", 24_464, 15_300_558_848,
     "c8a1a7718ccbeca4aa8c72142c78b05d443dea1629b37f9f1794c7283a353773"),
)


def check_second_day(binary: Path) -> None:
    beacon_path = EVIDENCE / "beacon-dec19.json"
    if hashlib.sha256(beacon_path.read_bytes()).hexdigest() != DAY19_BEACON_HASH:
        raise ValueError("December 19 signed beacon hash changed")
    beacon = json.loads(beacon_path.read_bytes())
    directory = EVIDENCE / "v2-dec19"
    report = json.loads((directory / "results.json").read_text(encoding="utf-8-sig"))
    identity = (
        report["schema"], report["curve"], report["date"], report["round"],
        report["handle"], report["released_sha256"], report["candidate_sha256"],
        report["beacon_sha256"], report["gpu_threads"], report["dp_bits"],
        report["complete"], len(report["runs"]),
    )
    expected = (
        "ecdlp-participant/cuda-negation-parity-matched-signed-solves/v1", "ecdlp-64",
        "2026-12-19", 34945012, "jgajek", RELEASE_HASH, CANDIDATE_HASH,
        DAY19_BEACON_HASH, 32768, 20, True, 4,
    )
    if identity != expected or beacon["round"] != 34945012:
        raise ValueError("December 19 comparison identity changed")
    proofs = {}
    rates = {}
    for row, (tag, nonce, revision, compute_ms, ops, digest) in zip(
        report["runs"], DAY19_PLAN, strict=True
    ):
        if (row["tag"], row["nonce"], row["revision"], row["compute_ms"],
                row["total_ops"], row["proof"], row["proof_sha256"],
                row["cuda_peer_pids"]) != (
                    tag, nonce, revision, compute_ms, ops, f"{tag}/proof.json",
                    digest, [14268]):
            raise ValueError(f"{tag}: December 19 run changed")
        proof_path = directory / row["proof"]
        raw = proof_path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError(f"{tag}: December 19 proof hash changed")
        proof = json.loads(raw)
        if (proof["curve_id"], proof["handle"], proof["beacon"], proof["message"],
                proof["threads"], proof["compute_ms"], proof["total_ops"],
                proof["engine_revision"]) != (
                    "ecdlp-64", "jgajek", beacon,
                    "ecdlp.live|v1|ecdlp-64|34945012|jgajek", 32768,
                    compute_ms, ops, CORE + "+" + revision):
            raise ValueError(f"{tag}: December 19 signed proof changed")
        stderr = (directory / tag / "solve.stderr.log").read_text(encoding="utf-8")
        stdout = (directory / tag / "solve.stdout.log").read_text(encoding="utf-8")
        verify = (directory / tag / "verify.stdout.log").read_text(encoding="utf-8")
        if (f"fixed offline walk nonce: {nonce}" not in stderr or
                "Saved verified proof" not in stdout or
                "Valid: daily beacon, derived public key, handle-bound signature." not in verify):
            raise ValueError(f"{tag}: December 19 process logs changed")
        match = re.search(r"\[cuda\] [\d.]+s \| ([\d.]+) M ops/s", stderr)
        if match:
            rates[tag] = float(match.group(1))
        elif tag != "released-1":
            raise ValueError(f"{tag}: missing on-device rate")
        audit(proof)
        result = subprocess.run([str(binary), "verify", str(proof_path)],
                                capture_output=True, text=True, timeout=30, check=False)
        if result.returncode:
            raise ValueError(f"{tag}: native verifier failed: {result.stderr}")
        proofs[tag] = proof
    for index in (1, 2):
        released, parity = proofs[f"released-{index}"], proofs[f"parity-{index}"]
        if any(released[key] != parity[key] for key in (
                "beacon", "public_key_compressed", "message", "signature_hex")):
            raise ValueError(f"December 19 pair {index}: signed targets differ")
        if index == 2:
            print(f"December 19 pair 2: on-device logged rate "
                  f"{rates['parity-2'] / rates['released-2']:.3%} of released")
    print("Four December 19 signed CUDA proofs passed native and independent audits")


def check(binary: Path) -> None:
    beacon_path = EVIDENCE / "beacon.json"
    if hashlib.sha256(beacon_path.read_bytes()).hexdigest() != BEACON_HASH:
        raise ValueError("signed beacon hash changed")
    beacon = json.loads(beacon_path.read_bytes())
    directory = EVIDENCE / "v1-screen"
    report = json.loads((directory / "results.json").read_text(encoding="utf-8-sig"))
    identity = (
        report["schema"], report["curve"], report["date"], report["round"],
        report["handle"], report["binary_sha256"], report["beacon_sha256"],
        report["gpu_threads"], report["dp_bits"], report["complete"], len(report["runs"]),
    )
    expected = (
        "ecdlp-participant/cuda-negation-matched-signed-solves/v1", "ecdlp-64",
        "2026-12-18", 34916212, "jgajek", RELEASE_HASH, BEACON_HASH,
        32768, 20, True, 4,
    )
    if identity != expected or beacon["round"] != report["round"]:
        raise ValueError("comparison identity changed")
    proofs = {}
    for row, (tag, nonce, orbit, compute_ms, ops, digest) in zip(
        report["runs"], V1_PLAN, strict=True
    ):
        if (row["tag"], row["nonce"], row["orbit"], row["compute_ms"],
                row["total_ops"], row["proof"], row["proof_sha256"]) != (
                    tag, nonce, orbit, compute_ms, ops, f"{tag}/proof.json", digest):
            raise ValueError(f"{tag}: report changed")
        if row["cuda_peer_pids"] != [14268]:
            raise ValueError(f"{tag}: peer workload changed")
        proof_path = directory / row["proof"]
        raw = proof_path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError(f"{tag}: proof hash changed")
        proof = json.loads(raw)
        revision = CORE + ("+negation-orbit-v1" if orbit else "")
        if (proof["curve_id"], proof["handle"], proof["beacon"], proof["message"],
                proof["threads"], proof["compute_ms"], proof["total_ops"],
                proof["engine_revision"]) != (
                    "ecdlp-64", "jgajek", beacon,
                    "ecdlp.live|v1|ecdlp-64|34916212|jgajek", 32768,
                    compute_ms, ops, revision):
            raise ValueError(f"{tag}: signed proof identity or metrics changed")
        stderr = (directory / tag / "solve.stderr.log").read_text(encoding="utf-8")
        stdout = (directory / tag / "solve.stdout.log").read_text(encoding="utf-8")
        verify = (directory / tag / "verify.stdout.log").read_text(encoding="utf-8")
        if (f"fixed offline walk nonce: {nonce}" not in stderr or
                "Saved verified proof" not in stdout or
                "Valid: daily beacon, derived public key, handle-bound signature." not in verify):
            raise ValueError(f"{tag}: process logs changed")
        audit(proof)
        result = subprocess.run([str(binary), "verify", str(proof_path)],
                                capture_output=True, text=True, timeout=30, check=False)
        if result.returncode:
            raise ValueError(f"{tag}: native verifier failed: {result.stderr}")
        proofs[tag] = proof
    for index in (1, 2):
        baseline, orbit = proofs[f"baseline-{index}"], proofs[f"orbit-{index}"]
        if any(baseline[key] != orbit[key] for key in (
                "beacon", "public_key_compressed", "message", "signature_hex")):
            raise ValueError(f"pair {index}: signed targets differ")
        base_rate = baseline["total_ops"] / baseline["compute_ms"]
        orbit_rate = orbit["total_ops"] / orbit["compute_ms"]
        print(f"Pair {index}: negation kernel operation rate {orbit_rate / base_rate:.3%} "
              "of full-point L2")
    print("Four released-mode signed CUDA proofs passed native and independent audits")

    directory = EVIDENCE / "v2-compare"
    report = json.loads((directory / "results.json").read_text(encoding="utf-8-sig"))
    identity = (
        report["schema"], report["curve"], report["date"], report["round"],
        report["handle"], report["released_sha256"], report["candidate_sha256"],
        report["beacon_sha256"], report["gpu_threads"], report["dp_bits"],
        report["complete"], len(report["runs"]),
    )
    expected = (
        "ecdlp-participant/cuda-negation-parity-matched-signed-solves/v1", "ecdlp-64",
        "2026-12-18", 34916212, "jgajek", RELEASE_HASH, CANDIDATE_HASH,
        BEACON_HASH, 32768, 20, True, 4,
    )
    if identity != expected:
        raise ValueError("parity comparison identity changed")
    proofs = {}
    rates = {}
    for row, (tag, nonce, revision, compute_ms, ops, digest) in zip(
        report["runs"], V2_PLAN, strict=True
    ):
        if (row["tag"], row["nonce"], row["revision"], row["compute_ms"],
                row["total_ops"], row["proof"], row["proof_sha256"]) != (
                    tag, nonce, revision, compute_ms, ops, f"{tag}/proof.json", digest):
            raise ValueError(f"{tag}: parity report changed")
        if row["cuda_peer_pids"] != [14268]:
            raise ValueError(f"{tag}: peer workload changed")
        proof_path = directory / row["proof"]
        raw = proof_path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError(f"{tag}: parity proof hash changed")
        proof = json.loads(raw)
        if (proof["curve_id"], proof["handle"], proof["beacon"], proof["message"],
                proof["threads"], proof["compute_ms"], proof["total_ops"],
                proof["engine_revision"]) != (
                    "ecdlp-64", "jgajek", beacon,
                    "ecdlp.live|v1|ecdlp-64|34916212|jgajek", 32768,
                    compute_ms, ops, CORE + "+" + revision):
            raise ValueError(f"{tag}: parity proof identity or metrics changed")
        stderr = (directory / tag / "solve.stderr.log").read_text(encoding="utf-8")
        stdout = (directory / tag / "solve.stdout.log").read_text(encoding="utf-8")
        verify = (directory / tag / "verify.stdout.log").read_text(encoding="utf-8")
        if (f"fixed offline walk nonce: {nonce}" not in stderr or
                "Saved verified proof" not in stdout or
                "Valid: daily beacon, derived public key, handle-bound signature." not in verify):
            raise ValueError(f"{tag}: parity process logs changed")
        match = re.search(r"\[cuda\] [\d.]+s \| ([\d.]+) M ops/s", stderr)
        if not match:
            raise ValueError(f"{tag}: missing on-device rate")
        rates[tag] = float(match.group(1))
        audit(proof)
        result = subprocess.run([str(binary), "verify", str(proof_path)],
                                capture_output=True, text=True, timeout=30, check=False)
        if result.returncode:
            raise ValueError(f"{tag}: native verifier failed: {result.stderr}")
        proofs[tag] = proof
    for index in (1, 2):
        released, parity = proofs[f"released-{index}"], proofs[f"parity-{index}"]
        if any(released[key] != parity[key] for key in (
                "beacon", "public_key_compressed", "message", "signature_hex")):
            raise ValueError(f"parity pair {index}: signed targets differ")
        normalized = (parity["total_ops"] / parity["compute_ms"]) / (
            released["total_ops"] / released["compute_ms"])
        steady = rates[f"parity-{index}"] / rates[f"released-{index}"]
        print(f"Parity pair {index}: proof-normalized rate {normalized:.3%} of released; "
              f"on-device logged rate {steady:.3%}")
    print("Eight December 18 signed CUDA proofs passed native and independent audits")
    check_second_day(binary)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
