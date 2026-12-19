"""Audit signed SS-128 lattice pairs and an uninstrumented production solve."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/benchmarks/ss128-lattice-profile-2026-12-19"
FIELD_LOGS = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
CASES = (
    ("dec19-baseline", EVIDENCE, 34945012, 252102, 1463651,
     "94cfd8dc73992d927858ba734afad2275a8fd53f8fe381ce9bc79db2ce01c525"),
    ("dec19-candidate", EVIDENCE / "candidate", 34945012, 10993, 1442179,
     "1ca48c5857ca11c2b887ccf72748dc008f6741723c8f7fe967189fad5e9666f2"),
    ("dec15-baseline", EVIDENCE / "dec15/baseline", 34829812, 163439, 944352,
     "41cc41add90bf4295056ddad51241fc36baaa9196ecb4ea7bc21fdf88b3a1803"),
    ("dec15-candidate", EVIDENCE / "dec15/candidate", 34829812, 7457, 937136,
     "70f13909ac8c95e567e17dee07956c3ee40162fac5d3a529ba804bc6598f6814"),
)
PRODUCTION = ("dec17-production", EVIDENCE / "production", 34887412, 2498, 225889,
              "ec117884cbcf9d0a0843a0b2bcbf86ec11b4e275d1915b4d17d3ca10d4dcc3ea")


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def inspect(case: tuple, binary: Path, profile_required: bool = True) -> tuple[dict, dict | None]:
    name, directory, round_number, milliseconds, trials, expected_sha = case
    proof_path = directory / "proof.json"
    require(hashlib.sha256(proof_path.read_bytes()).hexdigest() == expected_sha,
            f"{name}: proof byte hash changed")
    proof = json.loads(proof_path.read_text(encoding="utf-8"))
    require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek",
            f"{name}: wrong curve or handle")
    require(proof["beacon"]["round"] == round_number and proof["threads"] == 16,
            f"{name}: wrong signed round or workers")
    require(proof["compute_ms"] == milliseconds and
            proof["engine_revision"].endswith("+tate-quartic-smooth-lift-v1"),
            f"{name}: time or solve method changed")
    stdout = (directory / "stdout.log").read_text(encoding="utf-8-sig")
    timers = re.findall(r"\(([0-9]+\.[0-9]{3})s, including certified precomputation replay\)",
                        stdout)
    require(timers == [f"{milliseconds / 1000:.3f}"],
            f"{name}: stdout timer disagrees with proof")
    stderr = (directory / "stderr.log").read_text(encoding="utf-8-sig")
    telemetry = re.findall(r"^Curve-log search: (\{.*\})$", stderr, re.MULTILINE)
    require(len(telemetry) == 1, f"{name}: target telemetry count changed")
    record = json.loads(telemetry[0])
    require(record == {"field_logs_sha256": FIELD_LOGS,
                       "method": "tate-dual-side-smooth-lift/v1", "trials": [0, trials]},
            f"{name}: target trials or certified logs changed")
    profiles = re.findall(r"^Quartic phase profile: (\{.*\})$", stderr, re.MULTILINE)
    require(len(profiles) == int(profile_required),
            f"{name}: unexpected phase profile count")
    profile = json.loads(profiles[0]) if profile_required else None
    if profile_required:
        require(set(profile) == {"basis_ns", "candidates_ns", "cofactors_ns",
                                 "families_ns", "completed_families"},
                f"{name}: phase profile shape changed")
        # The winning family can leave before its family-total timer is recorded;
        # its stage timers still count. Allow that small edge without allowing a
        # grossly inconsistent profile.
        stages = profile["basis_ns"] + profile["candidates_ns"] + profile["cofactors_ns"]
        require(all(isinstance(value, int) and value > 0 for value in profile.values()) and
                stages < profile["families_ns"] * 1.001 and
                profile["completed_families"] > 0,
                f"{name}: phase profile is inconsistent")
    verified = subprocess.run([str(binary), "verify", str(proof_path)], capture_output=True,
                              text=True, timeout=30, check=False)
    require(verified.returncode == 0, f"{name}: native verifier failed: {verified.stderr}")
    audit(proof)
    return proof, profile


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    evidence = [inspect(case, args.binary) for case in CASES]
    inspect(PRODUCTION, args.binary, profile_required=False)
    for left, right in ((0, 1), (2, 3)):
        base, candidate = evidence[left][0], evidence[right][0]
        for key in ("beacon", "public_key_compressed", "message", "signature_hex"):
            require(base[key] == candidate[key], f"signed pair changed: {key}")
    for left, right in ((0, 1), (2, 3)):
        baseline = CASES[left]
        candidate = CASES[right]
        base_rate = baseline[4] * 1000 / baseline[3]
        candidate_rate = candidate[4] * 1000 / candidate[3]
        print(f"{baseline[0][:5]}: complete signed target, "
              f"{base_rate:.1f} -> {candidate_rate:.1f} trials/s "
              f"({candidate_rate / base_rate:.2f}x)")
    print("dec17: uninstrumented production build, complete signed target in 2.498 s")


if __name__ == "__main__":
    main()
