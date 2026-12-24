"""Audit the Windows Char3 sprint's no-submission signed rehearsal."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs/validation-char3-sprint-2026-12-24"
ORIGINAL = ROOT / "docs/validation-char3-qpa-2026-12-24"
OFFICIAL = ROOT / "docs/validation-char3-v094-official-2026-12-24"
EXPECTED = {
    "char3-163": (12895, 16, "ed61a54c95ba23b0c59459aac70387f3c62e5962f7ed4f514af7569f08f34394"),
    "char3-97": (2911, 16, "2a52cbfad69154025891494adf7b3f3a16fe8457951102ebe2fe6e45c9786994"),
}
OFFICIAL_EXPECTED = {
    "char3-163": (13185, "8b59cbd884f6a26ee9f505120427c3b5e9cc5304cc160e73e292517db96d5ab9"),
    "char3-97": (2890, "130c8a305239687d0afb649491dd82820c3dcf3169fad47d35c61330f9ffbb53"),
}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    binary = parser.parse_args().binary.resolve()
    log = (DATA / "char3-sprint.log").read_bytes()
    assert hashlib.sha256(log).hexdigest() == "715e154ad9e12eb00273193112672b7d4834c0b9cda57e2fd9c0588e873e04e5"
    text = log.decode("utf-8")
    assert text.count("Both signed historical proofs reverified; none submitted") == 2
    for curve, (compute_ms, threads, sha256) in EXPECTED.items():
        path = DATA / f"{curve}-35089012-jgajek.json"
        raw = path.read_bytes()
        assert hashlib.sha256(raw).hexdigest() == sha256, f"{curve}: proof hash"
        proof = json.loads(raw)
        original = json.loads((ORIGINAL / f"{curve}-2026-12-24-jgajek.json").read_text(encoding="utf-8"))
        assert proof["curve_id"] == curve and proof["handle"] == "jgajek"
        assert proof["beacon"]["round"] == 35089012 and proof["beacon"] == original["beacon"]
        assert proof["public_key_compressed"] == original["public_key_compressed"]
        assert proof["signature_hex"] == original["signature_hex"]
        assert proof["compute_ms"] == compute_ms and proof["threads"] == threads
        assert proof["engine_revision"].endswith("+char3-qpa-gevermann-7f046cb-v1")
        subprocess.run([str(binary), "verify", str(path)], check=True, capture_output=True)
        assert text.count(f"{curve} signed rehearsal proof verified") == 2
        print(f"{curve}: signed runner proof and restart audit verified")

    for curve, (compute_ms, sha256) in OFFICIAL_EXPECTED.items():
        path = OFFICIAL / f"{curve}-35089012-jgajek.json"
        raw = path.read_bytes()
        assert hashlib.sha256(raw).hexdigest() == sha256, f"{curve}: official proof hash"
        proof = json.loads(raw)
        original = json.loads((ORIGINAL / f"{curve}-2026-12-24-jgajek.json").read_bytes())
        assert proof["curve_id"] == curve and proof["handle"] == "jgajek"
        assert proof["beacon"] == original["beacon"]
        assert proof["public_key_compressed"] == original["public_key_compressed"]
        assert proof["signature_hex"] == original["signature_hex"]
        assert proof["compute_ms"] == compute_ms and proof["threads"] == 16
        assert proof["engine_revision"].endswith("+char3-qpa-gevermann-7f046cb-v1")
        subprocess.run([str(binary), "verify", str(path)], check=True, capture_output=True)
        print(f"{curve}: published v0.7.94 signed rehearsal proof verified")


if __name__ == "__main__":
    main()
