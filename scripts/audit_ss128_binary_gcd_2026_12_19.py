"""Audit the complete signed SS-128 cofactor-profile and binary-GCD pair."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
FIELD_LOGS = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
CASES = (
    ("baseline", ROOT / "docs/benchmarks/ss128-cofactor-profile-2026-12-19",
     11198, 1456931, 91074, 27990486700,
     "38ecfee7091591c16af61180e69ee3b65e21508adecc13f782e4b2b42c48678f"),
    ("binary-gcd", ROOT / "docs/benchmarks/ss128-binary-gcd-2026-12-19",
     9572, 1441763, 90126, 4415721700,
     "a8ceca8713b70b9a1ab09e45d2594706718b2d8c8cc95559518e2cd4eb3f51d5"),
)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def inspect(case: tuple, binary: Path) -> dict:
    name, directory, milliseconds, trials, calls, gcd_ns, digest = case
    path = directory / "proof.json"
    require(hashlib.sha256(path.read_bytes()).hexdigest() == digest,
            f"{name}: proof hash changed")
    proof = json.loads(path.read_text(encoding="utf-8"))
    require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek"
            and proof["beacon"]["round"] == 34945012 and proof["threads"] == 16,
            f"{name}: wrong signed target or worker count")
    require(proof["compute_ms"] == milliseconds and
            proof["engine_revision"].endswith("+tate-quartic-smooth-lift-v1"),
            f"{name}: wrong time or engine")
    stdout = (directory / "stdout.log").read_text(encoding="utf-8-sig")
    require(re.findall(r"\(([0-9]+\.[0-9]{3})s, including certified precomputation replay\)",
                       stdout) == [f"{milliseconds / 1000:.3f}"],
            f"{name}: stdout disagrees with proof")
    stderr = (directory / "stderr.log").read_text(encoding="utf-8-sig")
    searches = re.findall(r"^Curve-log search: (\{.*\})$", stderr, re.MULTILINE)
    require(len(searches) == 1 and json.loads(searches[0]) == {
        "field_logs_sha256": FIELD_LOGS,
        "method": "tate-dual-side-smooth-lift/v1",
        "trials": [0, trials],
    }, f"{name}: wrong field logs or trial count")
    profiles = re.findall(r"^Quartic cofactor profile: (\{.*\})$", stderr, re.MULTILINE)
    require(len(profiles) == 1, f"{name}: missing cofactor profile")
    profile = json.loads(profiles[0])
    require(profile["calls"] == calls and profile["gcd_ns"] == gcd_ns
            and profile["candidate_norms"] == calls * 16,
            f"{name}: wrong batch-GCD metrics")
    verified = subprocess.run([str(binary), "verify", str(path)], capture_output=True,
                              text=True, timeout=30, check=False)
    require(verified.returncode == 0,
            f"{name}: native verifier failed: {verified.stderr}")
    audit(proof)
    return proof


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    baseline, candidate = (inspect(case, args.binary) for case in CASES)
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        require(baseline[field] == candidate[field], f"signed target changed: {field}")
    base_rate = CASES[0][3] * 1000 / CASES[0][2]
    candidate_rate = CASES[1][3] * 1000 / CASES[1][2]
    require(candidate_rate > base_rate, "candidate did not improve trial rate")
    print(f"SS-128 signed target: {base_rate:.0f} -> {candidate_rate:.0f} trials/s "
          f"({candidate_rate / base_rate - 1:.2%} faster)")


if __name__ == "__main__":
    main()
