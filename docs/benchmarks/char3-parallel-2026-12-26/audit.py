"""Audit actual signed Char3 solves in the parallel prearm comparison."""

import argparse
import hashlib
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path


ROOT = Path(__file__).resolve().parent
DATE = "2026-12-26"
ROUND = 35146612
HANDLE = "jgajek"
FILES = {
    "live-char3-97.json": "879578fe805682704b0f57751d6f9b7e1ff0dd27135b95b0bb5a35445c883443",
    "live-char3-97-receipt.json": "1e79daf4516f47e621141725d4d2f068ba176a79c8ec69a9307d7b1ba34424d8",
    "proof-4022-bundle.json": "f576530e0298b15df8c9d84f4d4d14d10e442db0804ce691207fd3db3589ee28",
    "live-char3-163.json": "aa4a609273f1c42565c47ab9d6d68b36c48cf53697c5ba76cda39a4b15e56c6f",
    "live-char3-163-receipt.json": "85dd426d936bec96da7b42590c643c8af05e7c55478a720fb2dcbbebc8dbc80f",
    "proof-4026-bundle.json": "e740539dccffc191b994546dc448c5462798dbccc54e23c75757ff72f27ec32a",
    "parallel-a-char3-97.json": "d3074ef6ea16b815f1ab7f5db4dc6592964d73f432e17c0ebf7cd5109bbee9f1",
    "parallel-a-char3-163.json": "343fa8bf1f6812772ad15f004f32dbe778844375af6237eb79e05883bba9ff23",
    "parallel-b-char3-97.json": "83ec6aefbd6c24e237fc07d1e33e4def8c82888eaf6535d53cf2e14ed06bf751",
    "parallel-b-char3-163.json": "999fd7b4be8db96de9ec0145b06fb0d2469625ce80cf62fcc05543ab6221fe84",
    "parallel-8x16-char3-97.json": "05a40db2dcc73ff356df1189ffc547992a90c4b7cda6f7ba7720c024f66014c6",
    "parallel-8x16-char3-163.json": "506a0f3c2ce6858092639d0849a73db8627834aaf9e30fa037d154b70e9a4095",
}
CURVES = {
    "char3-97": {"id": 4022, "live_ms": 3879, "site_ms": 4262,
                 "trials": {"parallel-a": (16, 5760), "parallel-b": (16, 5719),
                            "parallel-8x16": (8, 11215)}},
    "char3-163": {"id": 4026, "live_ms": 18421, "site_ms": 23700,
                  "trials": {"parallel-a": (16, 16874), "parallel-b": (16, 16534),
                             "parallel-8x16": (16, 16289)}},
}


def checked(name: str) -> dict:
    raw = (ROOT / name).read_bytes()
    assert hashlib.sha256(raw).hexdigest() == FILES[name], f"{name}: digest"
    return json.loads(raw.decode("utf-8-sig"))


def verify(binary: Path, name: str) -> None:
    subprocess.run([str(binary), "verify", str(ROOT / name)],
                   check=True, capture_output=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    binary = parser.parse_args().binary.resolve()
    anchor_ms = int(datetime.fromisoformat(DATE).replace(tzinfo=timezone.utc).timestamp() * 1000)
    for curve, expected in CURVES.items():
        live_name = f"live-{curve}.json"
        live = checked(live_name)
        receipt = checked(f"live-{curve}-receipt.json")
        bundle = checked(f"proof-{expected['id']}-bundle.json")
        message = f"ecdlp.live|v1|{curve}|{ROUND}|{HANDLE}"
        assert live["curve_id"] == curve and live["handle"] == HANDLE
        assert live["beacon"]["round"] == ROUND and live["message"] == message
        assert live["compute_ms"] == expected["live_ms"] and live["threads"] == 16
        assert live["engine_revision"].endswith("+char3-qpa-gevermann-7f046cb-v1")
        sub = receipt["submission"]
        assert receipt["ok"] is True and receipt["dailyRank"] == 1
        assert receipt["isFirstBlood"] is True and receipt["isAllTimeRecord"] is False
        assert sub["id"] == expected["id"]
        assert sub["curveId"] == curve and sub["handle"] == HANDLE
        assert sub["round"] == ROUND and sub["utcDate"] == DATE
        assert sub["computeMs"] == expected["live_ms"]
        assert sub["solveMs"] == expected["site_ms"] == sub["receivedAtMs"] - anchor_ms
        assert sub["signatureHex"] == live["signature_hex"]
        assert sub["publicKeyHex"] == live["public_key_compressed"]
        assert sub["verifiedBy"] == "bigint-char3"
        assert bundle["schema"] == "ecdlp.live/offline-verification-bundle/v1"
        assert bundle["canonicalUrl"] == f"https://ecdlp.live/proof/{expected['id']}"
        published = bundle["proof"]
        assert published["id"] == expected["id"] and published["curveId"] == curve
        assert published["handle"] == HANDLE and published["canonicalMessage"] == message
        assert published["signatureHex"] == live["signature_hex"]
        assert published["computeMsSelfReported"] == expected["live_ms"]
        assert published["solveMs"] == expected["site_ms"]
        assert published["verifiedAtMs"] == sub["verifiedAtMs"]
        assert bundle["curve"]["derivedPublicKey"]["compressedHex"] == live["public_key_compressed"]
        assert bundle["drand"]["round"] == ROUND and bundle["drand"]["utcDate"] == DATE
        assert bundle["drand"]["randomnessHex"] == live["beacon"]["randomness"]
        assert bundle["drand"]["signatureHex"] == live["beacon"]["signature"]
        for key in ("bucketKey", "contentHashHex", "leafIndex"):
            assert bundle["transparencyLog"][key] == receipt["transparencyLog"][key]
        verify(binary, live_name)
        for label, (threads, compute_ms) in expected["trials"].items():
            name = f"{label}-{curve}.json"
            proof = checked(name)
            assert proof["curve_id"] == curve and proof["handle"] == HANDLE
            assert proof["beacon"] == live["beacon"]
            assert proof["public_key_compressed"] == live["public_key_compressed"]
            assert proof["message"] == message and proof["signature_hex"] == live["signature_hex"]
            assert proof["engine_revision"] == live["engine_revision"]
            assert proof["threads"] == threads and proof["compute_ms"] == compute_ms
            verify(binary, name)
        print(f"{curve}: site proof #{expected['id']} and three same-target signed trials verified")


if __name__ == "__main__":
    main()
