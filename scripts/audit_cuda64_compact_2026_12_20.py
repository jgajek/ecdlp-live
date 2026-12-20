"""Audit full signed ECDLP-64 solves with 96- and 64-bit table rows."""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import statistics
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda64-compact-2026-12-20"
ROUNDS = (34801012, 34829812, 34858612, 34887412, 34916212, 34945012, 34973812)
BINARY_SHA256 = {
    "baseline": "ef74c0be43be7fe5bff06e2560959605f32bc738cdc32caece81d16e9f57894c",
    "candidate": "4a28ea69d96a9303ff3788b5d2884a644dbb6f4e52ed2a27ef3e05303655275b",
    "candidate-fill75": "4a28ea69d96a9303ff3788b5d2884a644dbb6f4e52ed2a27ef3e05303655275b",
}
PROOF_SHA256 = {
    "baseline": (
        "b2acde7f64b976c66fd83d6e145ea00b87b1916f8615c51638a1c61c941c2839",
        "0781b5b8b7de026544c433e5829392bad7a605535eb0301d621120a68d6b1cba",
        "dbc98ae18bac19263c2c2b5f6e5f6546c3bba1f97f1d688e4262b579c3423d21",
        "29884a4c5eeb2fed020f211704318dcc6629f2bfe10d4337f3fafec752374dea",
        "83cbeb62731a8d86dde32e523b46aef6f07fd2bd98aeedcb9a48121885e0cf7b",
        "d3ef353be619a3dfcfeb8ce579b0b16d091ac40d8e33433f89d3262b67db64ed",
        "9d45a02827b1908419cea2a303e755b4117ff4a4f97155c6fd19ccc35772e323",
    ),
    "candidate": (
        "8f6401683d887fc719819bc77d42f44707a118309bd40a62277604f6d6dfb75a",
        "af3ce9b1f8f0996d1cc82d2e346e964a507ef2cdb269872749fa7ef71bdb9516",
        "7121ee9358dc880bd19662295ea98c7240202671876bbe4a33a191d228d3646a",
        "c81a2c1aed0ac40f3ab7bdf4f65ed7ec2d616171e57702905798f8b1e5559311",
        "ab86ba2b21d11d1c24d19bd20e685d56114229b626f1d5fd3b228bbe6d6db365",
        "ecc99d76f4875cc0a448d9b389205fddf91e7bfd4786bcfc9c619bfdab9367e1",
        "022f7f97a2aa3ef65fd5eddee5bfdcf5e63b98b7d3d938da7271b7916ac283d4",
    ),
    "candidate-fill75": (
        "69ef327d104daf09f3c9985d537c3a39ddbd2f88289a6c7aeeefd39fff1f4450",
        "b4b31d1c9728d2b6638986c44fcde0678cb6760e453fe15f19b81c146a437bc6",
        "6fd54c1189729dc3fbb850cbdf78f60b44f35b1480ecac7eb3edeb96d6929071",
        "9a175ce5f454edfe9ad55c32d2955902f370875df4c6126ff4cf6362cc7ddf48",
        "643e920d9975627f2515624aefd52334d23264c744a6509870235f0b6ac10b1a",
        "a0a69db66cb70426f2cb330b0d9681465b9c15c64ab639cfeee99b8b29983d6e",
        "8a3b0c8118add9cd440f8d114d6695463e697a8a403b9299083af66effcc0540",
    ),
}
SIGNED_FIELDS = ("beacon", "public_key_compressed", "message", "signature_hex")


def check(binary: Path) -> dict:
    cases = {}
    for variant in ("baseline", "candidate", "candidate-fill75"):
        meta = json.loads((EVIDENCE / f"{variant}-series-meta.json").read_text(encoding="utf-8"))
        if meta["exit"] != 0 or meta["binary_sha256"] != BINARY_SHA256[variant]:
            raise ValueError(f"{variant}: process or binary identity mismatch")
        output = (EVIDENCE / f"{variant}-series.stdout.log").read_text(encoding="utf-8")
        rows = [json.loads(line) for line in output.splitlines()]
        if len(rows) != len(ROUNDS):
            raise ValueError(f"{variant}: incomplete signed series")
        proofs = []
        for index, (round_number, row) in enumerate(zip(ROUNDS, rows, strict=True)):
            name = f"ecdlp-64-{round_number}-precomputed-jgajek.json"
            path = EVIDENCE / f"{variant}-series" / name
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            if digest != PROOF_SHA256[variant][index]:
                raise ValueError(f"{variant}/{round_number}: proof bytes changed")
            proof = json.loads(path.read_text(encoding="utf-8"))
            fill_percent = 75 if variant == "candidate-fill75" else 50
            if (PureWindowsPath(row["proof"]).name != name
                    or row["curve"] != "ecdlp-64" or row["round"] != round_number
                    or row["stored_endpoints"] != (1 << 29) * fill_percent // 100
                    or row["table_slots"] != 1 << 29
                    or row["table_fill_percent"] != fill_percent
                    or row["table_reused"] is not (index > 0)
                    or row["cache_loaded"] is not False
                    or row["prepared_before_beacon"] is not True
                    or row["submitted"] is not False
                    or proof["curve_id"] != "ecdlp-64"
                    or proof["handle"] != "jgajek"
                    or proof["threads"] != 65536
                    or proof["beacon"]["round"] != round_number):
                raise ValueError(f"{variant}/{round_number}: target or table metadata mismatch")
            elapsed_ms = 1000 * row["online_complete_seconds"]
            if not (0 < proof["compute_ms"] <= elapsed_ms < proof["compute_ms"] + 20):
                raise ValueError(f"{variant}/{round_number}: proof and online timers disagree")
            audit(proof)
            verified = subprocess.run(
                [str(binary), "verify", str(path)], capture_output=True,
                text=True, timeout=30, check=False,
            )
            if verified.returncode:
                raise ValueError(f"{variant}/{round_number}: native verifier: {verified.stderr}")
            proofs.append(proof)
        cases[variant] = proofs

    for index, round_number in enumerate(ROUNDS):
        left = cases["baseline"][index]
        for variant in ("candidate", "candidate-fill75"):
            right = cases[variant][index]
            if any(left[field] != right[field] for field in SIGNED_FIELDS):
                raise ValueError(f"{round_number}: {variant} solved a different target")

    return {
        "rounds": list(ROUNDS),
        "baseline_compute_ms": [proof["compute_ms"] for proof in cases["baseline"]],
        "candidate_compute_ms": [proof["compute_ms"] for proof in cases["candidate"]],
        "candidate_fill75_compute_ms": [proof["compute_ms"] for proof in cases["candidate-fill75"]],
        "baseline_median_ms": statistics.median(proof["compute_ms"] for proof in cases["baseline"]),
        "candidate_median_ms": statistics.median(proof["compute_ms"] for proof in cases["candidate"]),
        "candidate_fill75_median_ms": statistics.median(proof["compute_ms"] for proof in cases["candidate-fill75"]),
        "baseline_table_bytes": (1 << 29) * 16,
        "candidate_table_bytes": (1 << 29) * 12,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    print(json.dumps(check(parser.parse_args().binary), indent=2))
