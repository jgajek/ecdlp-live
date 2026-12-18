"""Audit the complete signed ECDLP-80 two-fold/512-step CPU comparison."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
CANDIDATE = ROOT / "docs/benchmarks/cpu80-twofold-batch512-2026-12-18"
BASE_512 = ROOT / "docs/benchmarks/cpu80-batch512-2026-12-18"
BASE_TWOFOLD = ROOT / "docs/benchmarks/cpu80-twofold-2026-12-18"
OUTPUT = CANDIDATE / "audited-result.json"

EXPECTED_SOURCE = "6a5095ffc32d5c2d4756f743b129e49f2b311003befae31e534e001af1ed565c"
EXPECTED_BINARY = "14a3aea9a5b4ab25bfe06f89774e3468e80fc0c1ae6b12a52f4298bf0429a962"
EXPECTED_BEACON = "26038b741fc9e289ae2a406b99dc08282f7ea1d98ab284b02b4a83726289c080"
EXPECTED_FILES = {
    CANDIDATE: {
        "proof.json": "bc54429967aef029b1da27320c5de607a2ed446940f7b33e03b4e6b59e25e84a",
        "collector-result.json": "3bb34275fe14940557f4813fbca449e3b15d3535489410f66b580d9e3093d200",
        "solve.stderr.log": "5b57085ca1969be19beeb9732f89256aa5a6d9278182e47a4743c5fed3cfd7af",
        "solve.stdout.log": "02e45606b684f4ef49cf756adf396c15c2a0493f09f5eb6680857d7f36c01f2b",
        "verify.stdout.log": "6c3ac1063ec85dbe6b6cde88a5a498774bf0543751be8437d62b918918500546",
    },
    BASE_512: {
        "proof.json": "c64d0aab1d087b1b4225e6f205d1d8e47f77b245227083fe86a572ad43ac0a10",
        "collector-result.json": "7ebb959d912fbb775283704b64d067c4edc9d688755e5320ffd0750afda97b23",
    },
    BASE_TWOFOLD: {
        "proof.json": "7549e8f32c61d8b9aebccdee7c1044c28054bbe67a047946942dbf389007aca8",
        "collector-result.json": "c78d0d30ab483feed5476ea113000bb7615f95e46add24346833293cf61cf1d3",
    },
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def checked_artifacts(directory):
    for name, expected in EXPECTED_FILES[directory].items():
        if digest(directory / name) != expected:
            raise ValueError(f"archived evidence hash mismatch: {directory / name}")
    return load(directory / "proof.json"), load(directory / "collector-result.json")


def rate(proof, collector):
    return proof["total_ops"] / collector["solve_wall_seconds"]


def report(verifier, candidate_binary, source):
    if candidate_binary is not None and digest(candidate_binary) != EXPECTED_BINARY:
        raise ValueError("candidate binary hash mismatch")
    if source is not None and digest(source) != EXPECTED_SOURCE:
        raise ValueError("candidate source archive hash mismatch")
    proof, collector = checked_artifacts(CANDIDATE)
    batch_proof, batch_collector = checked_artifacts(BASE_512)
    twofold_proof, twofold_collector = checked_artifacts(BASE_TWOFOLD)
    if not (
        collector["schema"] == "ecdlp-participant/workstation-cpu-single-solve/v1"
        and collector["status"] == "verified-native"
        and collector["binary_version"] == "ecdlp 0.7.52"
        and collector["binary_sha256"] == EXPECTED_BINARY
        and collector["beacon_sha256"] == EXPECTED_BEACON
        and collector["date"] == "2026-12-17"
        and collector["round"] == proof["beacon"]["round"] == 34887412
        and collector["curve"] == proof["curve_id"] == "ecdlp-80"
        and collector["handle"] == proof["handle"] == "jgajek"
        and collector["backend"] == "word-seeded-negation"
        and collector["threads"] == proof["threads"] == 24
        and collector["seconds_budget"] == 43200
        and collector["proof"] == "proof.json"
        and collector["proof_sha256"] == EXPECTED_FILES[CANDIDATE]["proof.json"]
        and collector["reported_compute_ms"] == proof["compute_ms"]
        and collector["solve_wall_seconds"] >= proof["compute_ms"] / 1000
        and proof["total_ops"] > 0
    ):
        raise ValueError("incomplete or mismatched signed solve")
    for other in (batch_proof, twofold_proof):
        for field in ("beacon", "public_key_compressed", "signature_hex", "engine_revision"):
            if proof[field] != other[field]:
                raise ValueError(f"signed target differs from control: {field}")
    for item in (proof, batch_proof, twofold_proof):
        audit(item)
    subprocess.run([str(verifier), "verify", str(CANDIDATE / "proof.json")], check=True, capture_output=True)

    candidate_rate = rate(proof, collector)
    batch_rate = rate(batch_proof, batch_collector)
    twofold_rate = rate(twofold_proof, twofold_collector)
    return {
        "machine": "Windows 11 x64, i9-14900K; RTX 4090 concurrently searching BN-96",
        "target": "original signed 2026-12-17 ECDLP-80, handle jgajek",
        "candidate_source_commit": "4e3f962725f9abcab198f7049be233e46a86f9db",
        "candidate_source_archive_sha256": EXPECTED_SOURCE,
        "candidate_binary_sha256": EXPECTED_BINARY,
        "candidate_evidence_sha256": EXPECTED_FILES[CANDIDATE],
        "batch_512": {
            "wall_seconds": batch_collector["solve_wall_seconds"],
            "operations": batch_proof["total_ops"],
            "operations_per_second": round(batch_rate, 3),
        },
        "twofold_batch_256": {
            "wall_seconds": twofold_collector["solve_wall_seconds"],
            "operations": twofold_proof["total_ops"],
            "operations_per_second": round(twofold_rate, 3),
        },
        "twofold_batch_512": {
            "wall_seconds": collector["solve_wall_seconds"],
            "operations": proof["total_ops"],
            "operations_per_second": round(candidate_rate, 3),
        },
        "change_vs_batch_512_percent": round(100 * (candidate_rate / batch_rate - 1), 3),
        "change_vs_twofold_batch_256_percent": round(100 * (candidate_rate / twofold_rate - 1), 3),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True, help="Trusted native proof verifier")
    parser.add_argument("--candidate-binary", type=Path, help="Optional exact candidate executable to hash")
    parser.add_argument("--source", type=Path, help="Optional candidate source ZIP to hash")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    data = report(
        args.binary.resolve(),
        args.candidate_binary.resolve() if args.candidate_binary else None,
        args.source.resolve() if args.source else None,
    )
    if args.write:
        OUTPUT.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    elif load(OUTPUT) != data:
        raise ValueError("combined batch audit differs from exact signed evidence")
    print(
        "Audited combined signed proof; rate changes "
        f"{data['change_vs_batch_512_percent']:.3f}% vs 512-step control, "
        f"{data['change_vs_twofold_batch_256_percent']:.3f}% vs two-fold 256-step control"
    )


if __name__ == "__main__":
    main()
