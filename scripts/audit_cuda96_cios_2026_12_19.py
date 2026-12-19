"""Audit matched complete signed ECDLP-64 solves for the CUDA CIOS trial."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/cuda96-cios-2026-12-19"
PLAN = (
    ("baseline-1", "2026121801", 23_110_352_896, 20_931),
    ("candidate-1", "2026121801", 23_110_352_896, 23_854),
    ("candidate-2", "2026121802", 15_636_103_168, 17_097),
    ("baseline-2", "2026121802", 15_636_103_168, 16_649),
)


def check(binary: Path) -> None:
    report = json.loads((EVIDENCE / "results.json").read_text(encoding="utf-8-sig"))
    expected = (
        "ecdlp-participant/cuda-matched-signed-solves/v1", "ecdlp-64", "2026-12-18",
        "jgajek", 34916212,
        "67d51fee5692df331b82548b090495f3a1244be54789171f9ed511bdf196160d",
        "7f5b04b88072a7f2909cad17ebf23d95c6c408fd08342d261728e42004c919c0",
        "afa571b499225ce2131e97cb5501d61c4e455d5e526faa7873a94cfb0dcd9000",
        True, 4,
    )
    actual = (
        report["schema"], report["curve"], report["date"], report["handle"],
        report["round"], report["beacon_sha256"], report["baseline_sha256"],
        report["candidate_sha256"], report["complete"], len(report["runs"]),
    )
    if actual != expected or hashlib.sha256((EVIDENCE / "beacon.json").read_bytes()).hexdigest() != expected[5]:
        raise ValueError("matched trial or signed beacon identity changed")
    beacon = json.loads((EVIDENCE / "beacon.json").read_bytes())
    if beacon["round"] != report["round"]:
        raise ValueError("wrong beacon round")

    proofs = {}
    for row, (tag, nonce, ops, milliseconds) in zip(report["runs"], PLAN, strict=True):
        if (row["tag"], row["nonce"], row["status"], row["proof"],
            row["compute_ms"], row["ops"]) != (
                tag, nonce, "verified-native", f"{tag}/proof.json", milliseconds, None):
            raise ValueError(f"{tag}: unexpected run record")
        proof_path = EVIDENCE / row["proof"]
        raw = proof_path.read_bytes()
        proof = json.loads(raw)
        if hashlib.sha256(raw).hexdigest() != row["proof_sha256"]:
            raise ValueError(f"{tag}: proof hash changed")
        if (proof["curve_id"], proof["handle"], proof["beacon"], proof["message"],
            proof["total_ops"], proof["compute_ms"], proof["threads"],
            proof["engine_revision"]) != (
                "ecdlp-64", "jgajek", beacon,
                "ecdlp.live|v1|ecdlp-64|34916212|jgajek", ops, milliseconds, 32768,
                "07a74e0560607149c665a9707ae038b182574a82+cuda-mont96-v2"):
            raise ValueError(f"{tag}: signed proof or measured work changed")
        stderr = (EVIDENCE / tag / "solve.stderr.log").read_text(encoding="utf-16")
        stdout = (EVIDENCE / tag / "solve.stdout.log").read_text(encoding="utf-16")
        verify = (EVIDENCE / tag / "verify.stdout.log").read_text(encoding="utf-16")
        if (f"fixed offline walk nonce: {nonce}" not in stderr or
                "Saved verified proof" not in stdout or
                "Valid: daily beacon, derived public key, handle-bound signature." not in verify):
            raise ValueError(f"{tag}: signed process logs changed")
        audit(proof)
        result = subprocess.run([str(binary), "verify", str(proof_path)],
                                capture_output=True, text=True, timeout=30, check=False)
        if result.returncode:
            raise ValueError(f"{tag}: native verification failed: {result.stderr}")
        proofs[tag] = proof

    for index in (1, 2):
        baseline, candidate = proofs[f"baseline-{index}"], proofs[f"candidate-{index}"]
        if any(baseline[field] != candidate[field] for field in (
                "beacon", "public_key_compressed", "message", "signature_hex", "total_ops")):
            raise ValueError(f"pair {index}: different signed target or walk length")
        relative = baseline["compute_ms"] / candidate["compute_ms"] - 1
        print(f"Pair {index}: same {baseline['total_ops']:,} operations; "
              f"candidate proof-normalized rate {relative:+.3%}")
    print("Four complete signed CUDA proofs passed native and independent audits")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    check(parser.parse_args().binary)
