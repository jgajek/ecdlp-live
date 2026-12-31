"""Audit three complete signed Char3-163 phase-timing solves and raw logs."""

import argparse
import hashlib
import json
import re
import statistics
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
DATA = Path(__file__).resolve().parent
CONTROL = ROOT / "docs/benchmarks/char3-parallel-2026-12-26/live-char3-163.json"
RECEIPT = ROOT / "docs/benchmarks/char3-parallel-2026-12-26/live-char3-163-receipt.json"
BEACON = ROOT / "docs/benchmarks/char3-l1-counter-2026-12-26/signed-beacon.json"
PROFILE_SHA = "4638412af0d04473d087b50fffa9a5d4cfd9986def4dd179f79b82394fd3c585"
L1 = re.compile(r"\[Layer 1\] CF split found in ([\d.]+)s \((\d+) trials, 32 threads, cost=(\d+)\)")
L23 = re.compile(r"\[Layer 2\+3\] Completed descent in ([\d.]+)s "
                 r"\(L2=([\d.]+)s/(\d+) ClassQ, L3=([\d.]+)s: "
                 r"deg4=(\d+), deg3=(\d+), deg2=(\d+) "
                 r"\[dir=(\d+), flip=(\d+), q27=(\d+)\], cache_hits=(\d+)\)")


def checked(path: Path, sha: str, text_file: bool = False) -> bytes:
    data = path.read_bytes()
    if text_file:
        data = data.replace(b"\r\n", b"\n")
    assert hashlib.sha256(data).hexdigest() == sha, path
    return data


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    checked(DATA / "profile.patch", "61219765d95e8287a7c165865c68b458f865f931d2732633405fac4d86cbddff", text_file=True)
    checked(DATA / "run.ps1", "1e20fe4cb78a13759da393a2262a9d5577817a35bf1ad9f7a4f1dc6c35c199c2", text_file=True)
    control = json.loads(CONTROL.read_text(encoding="utf-8-sig"))
    receipt = json.loads(RECEIPT.read_text(encoding="utf-8-sig"))
    assert receipt["ok"] and receipt["submission"]["id"] == 4026
    assert receipt["submission"]["signatureHex"] == control["signature_hex"]
    assert json.loads(BEACON.read_text(encoding="utf-8-sig")) == control["beacon"]
    rows = json.loads((DATA / "raw-results.json").read_text(encoding="utf-8-sig"))
    assert len(rows) == 3
    for index, row in enumerate(rows, start=1):
        name = f"trial-{index:02}"
        assert row["name"] == name and row["binary_sha256"] == PROFILE_SHA
        proof_path = DATA / f"{name}-proof.json"
        proof = json.loads(checked(proof_path, row["proof_sha256"]))
        assert proof["curve_id"] == "char3-163" and proof["handle"] == "jgajek"
        assert proof["threads"] == 32 and proof["compute_ms"] == row["compute_ms"]
        assert "+char3-qpa-gevermann-7f046cb-v1" in proof["engine_revision"]
        for key in ("beacon", "public_key_compressed", "message", "signature_hex"):
            assert proof[key] == control[key], (name, key)
        stdout_bytes = (DATA / f"{name}-stdout.log").read_bytes()
        assert stdout_bytes.endswith(b"\n") and b"\r" not in stdout_bytes
        # C++ printed CRLF, while Rust's final proof line used LF. Git stores
        # portable LF-only text; reconstruct the captured bytes for its hash.
        original_stdout = stdout_bytes[:-1].replace(b"\n", b"\r\n") + b"\n"
        assert hashlib.sha256(original_stdout).hexdigest() == row["stdout_sha256"]
        stdout = stdout_bytes.decode("utf-8-sig")
        l1 = L1.search(stdout)
        l23 = L23.search(stdout)
        assert l1 is not None and l23 is not None, name
        assert (float(l1[1]), int(l1[2]), int(l1[3])) == (
            row["layer1_s"], row["layer1_trials"], row["layer1_cost"])
        actual_l23 = (float(l23[1]), float(l23[2]), int(l23[3]), float(l23[4]),
                      *(int(l23[i]) for i in range(5, 12)))
        recorded_l23 = tuple(row[key] for key in (
            "layer23_s", "layer2_s", "classq", "layer3_s", "deg4", "deg3",
            "deg2", "deg2_direct", "deg2_flip", "deg2_q27", "cache_hits"))
        assert actual_l23 == recorded_l23, name
        assert abs(row["layer23_s"] - row["layer2_s"] - row["layer3_s"]) <= 0.02
        assert (row["layer1_s"] + row["layer23_s"]) * 1000 <= row["compute_ms"] + 100
        subprocess.run([str(args.binary), "verify", str(proof_path)],
                       check=True, capture_output=True)
    assert statistics.median(row["layer1_s"] for row in rows) == 1.53
    assert statistics.median(row["layer2_s"] for row in rows) == 4.48
    assert statistics.median(row["layer3_s"] for row in rows) == 9.15
    assert statistics.median(row["deg2"] for row in rows) == 473135
    print("Three complete original signed Char3-163 profiles verified; "
          "median L1/L2/L3 = 1.53/4.48/9.15 s")


if __name__ == "__main__":
    main()
