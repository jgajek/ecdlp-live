"""Audit complete signed characteristic-three daily proofs and site receipts."""

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import subprocess


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def checked_json(directory: Path, name: str, expected_hash: str):
    require(Path(name).name == name, f"unsafe artifact name: {name}")
    raw = (directory / name).read_bytes()
    require(hashlib.sha256(raw).hexdigest() == expected_hash, f"{name}: SHA-256 mismatch")
    return json.loads(raw.decode("utf-8-sig"))


def audit(directory: Path, binary: Path) -> list[dict]:
    manifest = json.loads((directory / "manifest.json").read_text(encoding="utf-8"))
    require(manifest["schema"] == "ecdlp-participant/char3-daily-audit/v1", "manifest schema")
    date, round_number, handle = manifest["date"], manifest["round"], manifest["handle"]
    anchor_ms = int(datetime.fromisoformat(date).replace(tzinfo=timezone.utc).timestamp() * 1000)
    require(set(manifest["curves"]) == {"char3-97", "char3-163"}, "curve roster")
    results = []
    seen_ids = set()
    for curve, expected in manifest["curves"].items():
        proof_id = expected["proof_id"]
        require(proof_id not in seen_ids, f"{curve}: duplicate site ID")
        seen_ids.add(proof_id)
        proof = checked_json(directory, expected["proof"], expected["proof_sha256"])
        receipt = checked_json(directory, expected["receipt"], expected["receipt_sha256"])
        bundle = checked_json(directory, expected["bundle"], expected["bundle_sha256"])
        message = f"ecdlp.live|v1|{curve}|{round_number}|{handle}"
        require(proof["curve_id"] == curve and proof["handle"] == handle and
                proof["message"] == message and proof["beacon"]["round"] == round_number,
                f"{curve}: signed proof identity")
        require(proof["compute_ms"] == expected["compute_ms"] and
                proof["threads"] == expected["threads"] and
                proof["engine_revision"].endswith("+char3-qpa-gevermann-7f046cb-v1"),
                f"{curve}: solve metadata")
        submission = receipt["submission"]
        require(receipt["ok"] is True and receipt["isFirstBlood"] is True and
                receipt["dailyRank"] == 1 and receipt["isAllTimeRecord"] is False and
                submission["id"] == proof_id and
                submission["curveId"] == curve and submission["handle"] == handle and
                submission["round"] == round_number and submission["utcDate"] == date and
                submission["computeMs"] == expected["compute_ms"] and
                submission["solveMs"] == expected["site_ms"] and
                submission["solveMs"] == submission["receivedAtMs"] - anchor_ms,
                f"{curve}: site receipt")
        require(submission["publicKeyHex"] == proof["public_key_compressed"] and
                submission["signatureHex"] == proof["signature_hex"] and
                submission["verifiedBy"] == "bigint-char3", f"{curve}: receipt proof match")
        require(bundle["schema"] == "ecdlp.live/offline-verification-bundle/v1" and
                bundle["canonicalUrl"] == f"https://ecdlp.live/proof/{proof_id}",
                f"{curve}: site bundle identity")
        published = bundle["proof"]
        drand = bundle["drand"]
        require(published["id"] == proof_id and published["curveId"] == curve and
                published["handle"] == handle and published["canonicalMessage"] == message and
                published["signatureHex"] == proof["signature_hex"] and
                published["computeMsSelfReported"] == expected["compute_ms"] and
                published["solveMs"] == expected["site_ms"] and
                published["verifiedAtMs"] == submission["verifiedAtMs"],
                f"{curve}: published proof")
        require(bundle["curve"]["derivedPublicKey"]["compressedHex"] ==
                proof["public_key_compressed"] and
                drand["utcDate"] == date and drand["round"] == round_number and
                drand["randomnessHex"] == proof["beacon"]["randomness"] and
                drand["signatureHex"] == proof["beacon"]["signature"],
                f"{curve}: published key or beacon")
        for key in ("bucketKey", "contentHashHex", "leafIndex"):
            require(bundle["transparencyLog"][key] == receipt["transparencyLog"][key],
                    f"{curve}: transparency log {key}")
        subprocess.run([str(binary), "verify", str(directory / expected["proof"])],
                       check=True, capture_output=True)
        results.append({"curve": curve, "proof_id": proof_id,
                        "compute_ms": expected["compute_ms"],
                        "site_ms": expected["site_ms"]})
    return results


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifact", required=True, type=Path)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    for row in audit(args.artifact.resolve(), args.binary.resolve()):
        print(f"{row['curve']}: site proof #{row['proof_id']}; "
              f"compute {row['compute_ms']} ms; site {row['site_ms']} ms")


if __name__ == "__main__":
    main()
