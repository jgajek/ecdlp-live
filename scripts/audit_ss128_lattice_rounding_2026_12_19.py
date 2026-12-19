"""Audit five complete signed SS-128 lattice-reduction solves."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

from audit_ecdsa import audit


ROOT = Path(__file__).resolve().parents[1]
DIRECTORY = ROOT / "docs/benchmarks/ss128-lattice-rounding-2026-12-19"
FIELD_LOGS = "59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283"
CASES = (
    ("baseline", 9443, 1458771, 91173, 100529635800,
     "aaaa72b5ceee1e222abec4b37578bb722481cf9922d88b78ae19e15184380b38"),
    ("rounding", 9114, 1466419, 91651, 96665925700,
     "d0d02451e676342b872eadfd3c2797f0dba80963b3c78c9510318e36348a32cf"),
    ("reuse", 7951, 1462515, 91407, 76935898700,
     "d069219b407e0f1ea176a275c389f635a9b80ea068473ee48206643f96a2498e"),
)
DEC18 = (
    ("dec18-baseline", 1456, 83875, 5242, 5628510600,
     "973e68cd5a2ae4f91c69d3c31bf83dc63e839e63c159eaf5621d230bc9fe57aa"),
    ("dec18-reuse", 1425, 91811, 5738, 4630701400,
     "ff669682399f6c5fcb4ae5c302f9d15a9b0a46d678d38dad25df818632be8f3d"),
)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def inspect(case: tuple, binary: Path, round_number: int) -> dict:
    name, milliseconds, trials, families, basis_ns, digest = case
    directory = DIRECTORY / name
    path = directory / "proof.json"
    require(hashlib.sha256(path.read_bytes()).hexdigest() == digest,
            f"{name}: proof hash changed")
    proof = json.loads(path.read_text(encoding="utf-8"))
    require(proof["curve_id"] == "ss-128" and proof["handle"] == "jgajek"
            and proof["beacon"]["round"] == round_number and proof["threads"] == 16,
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
    phases = re.findall(r"^Quartic phase profile: (\{.*\})$", stderr, re.MULTILINE)
    require(len(phases) == 1, f"{name}: missing phase profile")
    phase = json.loads(phases[0])
    require(phase["basis_ns"] == basis_ns and phase["completed_families"] == families,
            f"{name}: wrong lattice metrics")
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
    proofs = [inspect(case, args.binary, 34945012) for case in CASES]
    for proof in proofs[1:]:
        for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
            require(proofs[0][field] == proof[field], f"signed target changed: {field}")
    rates = [case[2] * 1000 / case[1] for case in CASES]
    require(rates[0] < rates[1] < rates[2], "trial rate did not improve")
    repeat = [inspect(case, args.binary, 34916212) for case in DEC18]
    for field in ("beacon", "public_key_compressed", "message", "signature_hex"):
        require(repeat[0][field] == repeat[1][field], f"Dec 18 signed target changed: {field}")
    repeat_rates = [case[2] * 1000 / case[1] for case in DEC18]
    require(repeat_rates[1] > repeat_rates[0], "Dec 18 trial rate did not improve")
    print(f"SS-128 Dec 19 signed trial rates: {rates[0]:.0f} -> {rates[1]:.0f} -> "
          f"{rates[2]:.0f}/s ({rates[2] / rates[0] - 1:.2%} above v0.7.59)")
    print(f"SS-128 Dec 18 signed trial rates: {repeat_rates[0]:.0f} -> "
          f"{repeat_rates[1]:.0f}/s ({repeat_rates[1] / repeat_rates[0] - 1:.2%})")


if __name__ == "__main__":
    main()
