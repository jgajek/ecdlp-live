"""Audit the two signed characteristic-three solves against public site bundles."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/validation-char3-qpa-2026-12-24"
ROUND = 35089012
HANDLE = "jgajek"
EXPECTED = {
    "char3-97": {
        "id": 3935,
        "compute_ms": 3422,
        "proof_sha256": "5b7a362c416d03f7b2d732bb7015b4a3dcb168256abcc18d6204191dc37dd655",
        "bundle_sha256": "225c92fe52eadb1c8d567b057e6cf21852b3f504764710a1cce2120bbd79bab6",
        "table_sha256": "ed97512128662e2a21be415962243d91def810dfd3dedd5edffcb31859f222c4",
        "glog_sha256": "c34e7940ba73296edd81efaf9aba0e2677e6aa606b8e5fe035f1998cfe836d82",
        "table_bytes": 1773492,
    },
    "char3-163": {
        "id": 3936,
        "compute_ms": 14499,
        "proof_sha256": "82a4423cc1d1008e1dc990353340fd0e3909f2c402d02c5375d2be4250405ffe",
        "bundle_sha256": "66cb63e14c258a36f87d80353304fd975dd542203732167e12ee7d960009b5a1",
        "table_sha256": "3773fa41033053e55fb49a99b02a72c02aac42cd9db690525254f1a145886506",
        "glog_sha256": "2dc94ce67dab9016aec1ef42a985c2b5a6e163bfbd2d45a2f8cbb51a05af1605",
        "table_bytes": 3547252,
    },
}


def load_checked(path: Path, sha256: str):
    raw = path.read_bytes()
    assert hashlib.sha256(raw).hexdigest() == sha256, f"{path}: SHA-256 mismatch"
    return json.loads(raw)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True, type=Path)
    binary = parser.parse_args().binary.resolve()
    for curve, expected in EXPECTED.items():
        proof_path = DATA / f"{curve}-2026-12-24-{HANDLE}.json"
        proof = load_checked(proof_path, expected["proof_sha256"])
        bundle = load_checked(DATA / f"{curve}-site-bundle.json", expected["bundle_sha256"])
        prep = json.loads((DATA / f"{curve}.result.json").read_text(encoding="utf-8-sig"))

        assert prep["schema"] == "ecdlp-participant/char3-qpa-prepare-result/v1"
        assert prep["status"] == "complete" and prep["curve"] == curve
        for key in ("table_sha256", "glog_sha256", "table_bytes"):
            assert prep[key] == expected[key], f"{curve}: prepared {key}"
        assert proof["curve_id"] == curve and proof["handle"] == HANDLE
        assert proof["beacon"]["round"] == ROUND
        assert proof["message"] == f"ecdlp.live|v1|{curve}|{ROUND}|{HANDLE}"
        assert proof["compute_ms"] == expected["compute_ms"]
        assert proof["engine_revision"].endswith("+char3-qpa-gevermann-7f046cb-v1")

        assert bundle["schema"] == "ecdlp.live/offline-verification-bundle/v1"
        assert bundle["canonicalUrl"] == f"https://ecdlp.live/proof/{expected['id']}"
        published = bundle["proof"]
        assert published["id"] == expected["id"] and published["curveId"] == curve
        assert published["handle"] == HANDLE and published["canonicalMessage"] == proof["message"]
        assert published["signatureHex"] == proof["signature_hex"]
        assert published["computeMsSelfReported"] == expected["compute_ms"]
        assert bundle["curve"]["derivedPublicKey"]["compressedHex"] == proof["public_key_compressed"]
        beacon = bundle["drand"]
        assert beacon["round"] == ROUND and beacon["utcDate"] == "2026-12-24"
        assert beacon["randomnessHex"] == proof["beacon"]["randomness"]
        assert beacon["signatureHex"] == proof["beacon"]["signature"]

        subprocess.run([str(binary), "verify", str(proof_path)], check=True, capture_output=True)
        print(f"{curve}: signed proof #{expected['id']} and site bundle verified")

    sweep_dir = ROOT / "docs/benchmarks/char3-qpa-prearm-2026-12-24"
    sweep = json.loads((sweep_dir / "results.json").read_text(encoding="utf-8"))
    original = json.loads((DATA / f"char3-163-2026-12-24-{HANDLE}.json").read_text(encoding="utf-8"))
    assert sweep["schema"] == "ecdlp-participant/char3-qpa-prearm-sweep/v1"
    assert sweep["curve"] == "char3-163" and sweep["round"] == ROUND
    assert sweep["handle"] == HANDLE and len(sweep["runs"]) == 5
    assert [run["threads"] for run in sweep["runs"]] == [12, 16, 20, 24, 32]
    assert sweep["factor_base_sha256"] == EXPECTED["char3-163"]["table_sha256"]
    assert sweep["generator_log_sha256"] == EXPECTED["char3-163"]["glog_sha256"]
    for run in sweep["runs"]:
        path = sweep_dir / run["proof"]
        proof = load_checked(path, run["proof_sha256"])
        assert proof["curve_id"] == "char3-163" and proof["handle"] == HANDLE
        assert proof["beacon"] == original["beacon"]
        assert proof["public_key_compressed"] == original["public_key_compressed"]
        assert proof["signature_hex"] == original["signature_hex"]
        assert proof["threads"] == run["threads"]
        assert proof["compute_ms"] == run["compute_ms"]
        assert run["command_elapsed_ms"] >= run["compute_ms"]
        subprocess.run([str(binary), "verify", str(path)], check=True, capture_output=True)
    print("char3-163: five same-target signed prearm solves verified")


if __name__ == "__main__":
    main()
