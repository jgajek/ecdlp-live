"""Audit the two actual signed SS-128 candidate-norm comparison pairs."""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from audit_ecdsa import audit as audit_ecdsa


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs" / "benchmarks" / "ss128-norm-dedup-2026-12-16"
BINARIES = {
    "baseline": "16aee91268523b4dd137392d113a1e54bf764c155a4ff36abdfbfa0b7331c33e",
    "candidate": "7081185c50996da480f99a53dbdbedc6433db8adcefcdb9098ca7ad081ce7e21",
}
ROUNDS = {"dec14": 34801012, "dec15": 34829812}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="native client for proof verification")
    args = parser.parse_args()

    manifest = json.loads((EVIDENCE / "manifest.json").read_text(encoding="utf-8"))
    require(
        manifest["schema"] == "ecdlp-participant/benchmark-evidence-manifest/v1",
        "unexpected evidence manifest schema",
    )
    files = {
        path.relative_to(EVIDENCE).as_posix(): path
        for path in EVIDENCE.rglob("*")
        if path.is_file() and path.name != "manifest.json"
    }
    require(set(files) == set(manifest["files"]), "evidence file set changed")
    for name, path in files.items():
        require(digest(path) == manifest["files"][name], f"evidence hash changed: {name}")

    for day, round_number in ROUNDS.items():
        directory = EVIDENCE / day
        rows = json.loads((directory / "results.json").read_text(encoding="utf-8-sig"))
        require(len(rows) == 2, f"{day}: expected a complete pair")
        require([row["name"] for row in rows] == ["baseline", "candidate"], f"{day}: run order changed")
        for row in rows:
            name = row["name"]
            proof_path = directory / f"{name}-proof.json"
            proof = json.loads(proof_path.read_text(encoding="utf-8"))
            require(row["binary_sha256"].lower() == BINARIES[name], f"{day}/{name}: executable changed")
            require(row["proof_sha256"].lower() == digest(proof_path), f"{day}/{name}: proof changed")
            require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek", f"{day}/{name}: proof identity changed")
            require(proof["beacon"]["round"] == round_number, f"{day}/{name}: round changed")
            require(proof["compute_ms"] == row["compute_ms"], f"{day}/{name}: compute timer changed")
            require(row["wall_ms"] >= row["compute_ms"] > 0, f"{day}/{name}: invalid timing")
            require(row["trials"][0] == 0 and row["trials"][1] > 0, f"{day}/{name}: missing fresh target search")
            audit_ecdsa(proof)
            if args.binary:
                verified = subprocess.run(
                    [str(args.binary), "verify", str(proof_path)],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                require(verified.returncode == 0, f"{day}/{name}: native proof verification failed: {verified.stderr}")
            print(f"Audited {day}/{name}: signed SS-128 proof and evidence hashes")


if __name__ == "__main__":
    main()
