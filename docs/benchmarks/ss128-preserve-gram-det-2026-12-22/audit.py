"""Replay the two signed SS-128 determinant-reuse comparisons."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "scripts"))
from audit_ecdsa import audit as audit_signature  # noqa: E402

BINARIES = {
    "baseline": "ca6b22f3aab8c988220a0d1cac8447b0715bee9b87917bc7f4cd6cc30d895489",
    "candidate": "1ea404367a0a02dc8c2d87d58dcddd1b59beecf633c7ecba587b597e5f8c3a22",
}
RELEASE_BASELINE = "9d4cf99fc9937425e1ad6e6105c2042233d3b850ca5b2ce4d641943df59cb8d0"
FOREST = "4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f"
LOGS = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
ORDER = {
    "2026-12-20": ("baseline", "candidate"),
    "2026-12-21": ("candidate", "baseline"),
    "2026-12-22": ("candidate", "baseline"),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def log_record(path, prefix):
    matches = [line[len(prefix):] for line in path.read_text(encoding="utf-8").splitlines()
               if line.startswith(prefix)]
    require(len(matches) == 1, f"expected one {prefix!r} in {path}")
    return json.loads(matches[0])


def case(date, variant, binary):
    directory = HERE / date / variant
    proof_path = directory / "proof.json"
    proof = json.loads(proof_path.read_text(encoding="utf-8"))
    result = json.loads((directory / "result.json").read_text(encoding="utf-8-sig"))
    require(result["date"] == date and result["variant"] == variant,
            f"case identity mismatch in {directory}")
    expected_binary = RELEASE_BASELINE if date == "2026-12-21" and variant == "baseline" else BINARIES[variant]
    require(result["binary_sha256"] == expected_binary, f"binary mismatch in {directory}")
    require(result["proof_sha256"] == sha256(proof_path), f"proof hash mismatch in {directory}")
    require(result["forest_sha256"] == FOREST, f"forest mismatch in {directory}")
    require(result["field_logs_sha256"] == LOGS, f"field-log mismatch in {directory}")
    require(result["threads"] == proof["threads"] == 16, f"thread mismatch in {directory}")
    require(result["affinity_mask"] == "0x0000ffff", f"affinity mismatch in {directory}")
    require(result["ecdlp96_active_at_start"] is True, f"GPU workload mismatch in {directory}")
    require(result["compute_ms"] == proof["compute_ms"] > 0,
            f"compute timer mismatch in {directory}")
    require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek",
            f"signed target mismatch in {directory}")
    require(proof["total_ops"] == 0, f"expected certified-log route in {directory}")
    audit_signature(proof)
    if binary:
        subprocess.run([str(binary), "verify", str(proof_path)], check=True,
                       capture_output=True, text=True)
    stderr = directory / "solve.stderr.log"
    search = log_record(stderr, "Curve-log search: ")
    phase = log_record(stderr, "Quartic phase profile: ")
    require(search["trials"] == result["trials"], f"trial count mismatch in {directory}")
    require(search["field_logs_sha256"] == LOGS, f"telemetry log mismatch in {directory}")
    require(phase == result["phase"], f"phase mismatch in {directory}")
    trials = sum(result["trials"])
    require(trials > 0 and phase["completed_families"] > 0,
            f"empty search in {directory}")
    require(0 < phase["basis_ns"] < phase["families_ns"],
            f"invalid phase timer in {directory}")
    return proof, result, trials


def audit(binary=None):
    require(sha256(HERE / "forest.zip") ==
            "bfc54db79e6949758085155fb6a23464a01ba1d589aacc1f60ba7df663668f0d",
            "shared forest archive hash mismatch")
    with zipfile.ZipFile(HERE / "forest.zip") as archived:
        require(set(archived.namelist()) == {"forest.json", "generator.json"},
                "unexpected shared forest archive files")
        require(hashlib.sha256(archived.read("forest.json")).hexdigest() == FOREST,
                "shared forest hash mismatch")
        require(hashlib.sha256(archived.read("generator.json")).hexdigest() ==
                "23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b",
                "shared generator hash mismatch")
    rows = []
    for date, order in ORDER.items():
        cases = {variant: case(date, variant, binary) for variant in order}
        left, right = (cases[variant][0] for variant in order)
        for key in ("curve_id", "handle", "beacon", "public_key_compressed",
                    "message", "signature_hex"):
            require(left[key] == right[key], f"{date}: different {key}")
        first = cases[order[0]][1]
        second = cases[order[1]][1]
        require(first["started_utc"] < second["started_utc"],
                f"{date}: comparison order changed")
        baseline = cases["baseline"]
        candidate = cases["candidate"]
        baseline_rate = baseline[2] * 1000 / baseline[1]["compute_ms"]
        candidate_rate = candidate[2] * 1000 / candidate[1]["compute_ms"]
        baseline_basis = baseline[1]["phase"]["basis_ns"] / baseline[2]
        candidate_basis = candidate[1]["phase"]["basis_ns"] / candidate[2]
        rows.append({"date": date, "baseline_trials_per_second": round(baseline_rate, 2),
                     "candidate_trials_per_second": round(candidate_rate, 2),
                     "trial_rate_change_percent": round(100 * (candidate_rate / baseline_rate - 1), 3),
                     "baseline_basis_ns_per_trial": round(baseline_basis, 2),
                     "candidate_basis_ns_per_trial": round(candidate_basis, 2),
                     "basis_change_percent": round(100 * (candidate_basis / baseline_basis - 1), 3)})
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="also verify each proof with the native client")
    args = parser.parse_args()
    print(json.dumps(audit(args.binary), indent=2))
