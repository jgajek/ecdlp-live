"""Verify a saved day's signed workstation proofs against public site bundles."""

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path, PureWindowsPath
import subprocess

from audit_ecdsa import audit as audit_signature


def check(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def audit_artifact(directory: Path, binary: Path) -> list[dict]:
    manifest = read_json(directory / "manifest.json")
    date = manifest["date"]
    round_number = manifest["round"]
    handle = manifest["handle"]
    anchor_ms = int(datetime.fromisoformat(date).replace(tzinfo=timezone.utc).timestamp() * 1000)
    seen_curves = set()
    seen_ids = set()
    proof_ids = {}
    saved_proofs = {}
    results = []
    for folder, expected in manifest["folders"].items():
        state = read_json(directory / folder / "status.json")
        beacon = read_json(directory / folder / "beacon.json")
        check(state["date"] == date and state["round"] == round_number,
              f"{folder}: state date/round")
        check(state["handle"] == handle and beacon["round"] == round_number,
              f"{folder}: state handle or beacon round")
        jobs = {job["curve"]: job for job in state["jobs"]}
        check(len(jobs) == len(state["jobs"]), f"{folder}: duplicate job")
        check({curve for curve, job in jobs.items() if job["status"] == "submitted"} == set(expected),
              f"{folder}: manifest does not cover every submitted job")
        for curve, proof_id in expected.items():
            check(curve not in seen_curves and proof_id not in seen_ids,
                  f"{curve}: duplicate curve or proof ID")
            seen_curves.add(curve)
            seen_ids.add(proof_id)
            proof_ids[curve] = proof_id
            job = jobs[curve]
            check(job["status"] == "submitted" and job["receipt"]["ok"],
                  f"{curve}: unsubmitted or rejected")
            receipt = job["receipt"]
            submitted = receipt["submission"]
            check(submitted["id"] == proof_id and submitted["curveId"] == curve and
                  submitted["handle"] == handle and submitted["round"] == round_number,
                  f"{curve}: receipt identity")
            proof_path = directory / folder / f"{curve}-{round_number}-{handle}.json"
            saved_proofs[curve] = proof_path
            proof = read_json(proof_path)
            check(proof["curve_id"] == curve and proof["handle"] == handle,
                  f"{curve}: proof identity")
            check(proof["message"] == f"ecdlp.live|v1|{curve}|{round_number}|{handle}",
                  f"{curve}: signed message")
            check(proof["beacon"]["round"] == round_number and
                  proof["beacon"]["randomness"] == beacon["randomness"] and
                  proof["beacon"]["signature"] == beacon["signature"],
                  f"{curve}: local beacon")
            check(submitted["publicKeyHex"] == proof["public_key_compressed"] and
                  submitted["signatureHex"] == proof["signature_hex"],
                  f"{curve}: receipt key/signature")
            if submitted.get("computeMs") is not None:
                check(submitted["computeMs"] == proof["compute_ms"],
                      f"{curve}: receipt compute time")
            audit_signature(proof)
            subprocess.run([str(binary), "verify", str(proof_path)],
                           check=True, capture_output=True)
            bundle = read_json(directory / "published-bundles" / f"{proof_id}.json")
            published = bundle["proof"]
            drand = bundle["drand"]
            check(bundle["schema"] == "ecdlp.live/offline-verification-bundle/v1",
                  f"{curve}: public schema")
            check(published["id"] == proof_id and published["curveId"] == curve and
                  published["handle"] == handle and
                  published["canonicalMessage"] == proof["message"],
                  f"{curve}: public identity")
            check(published["signatureHex"] == proof["signature_hex"] and
                  bundle["curve"]["derivedPublicKey"]["compressedHex"] == proof["public_key_compressed"],
                  f"{curve}: public key/signature")
            check(published["solveMs"] == submitted["solveMs"] and
                  published["verifiedAtMs"] == submitted["verifiedAtMs"],
                  f"{curve}: public receipt clock")
            public_compute = published.get("computeMsSelfReported")
            check(type(public_compute) is int and public_compute >= 0,
                  f"{curve}: public compute time")
            if curve not in manifest.get("sprint_backends", {}):
                check(public_compute == proof["compute_ms"],
                      f"{curve}: public compute time differs from saved proof")
            check(drand["round"] == round_number and drand["utcDate"] == date and
                  drand["randomnessHex"] == proof["beacon"]["randomness"] and
                  drand["signatureHex"] == proof["beacon"]["signature"],
                  f"{curve}: public beacon")
            if receipt.get("reconciled"):
                check(receipt.get("source") == "published-proof-bundle",
                      f"{curve}: reconciliation source")
            else:
                check(submitted["utcDate"] == date and
                      submitted["solveMs"] == submitted["receivedAtMs"] - anchor_ms,
                      f"{curve}: site clock")
            results.append({"curve": curve, "proof_id": proof_id,
                            "compute_ms": public_compute,
                            "site_ms": submitted["solveMs"]})
    check(results, "no submitted proofs listed")
    if "sprint_backends" in manifest:
        expected_backends = manifest["sprint_backends"]
        results_by_curve = {row["curve"]: row for row in results}
        logged = {}
        for path in sorted((directory / "sprint").glob("*.stdout.log")):
            for line in path.read_text(encoding="utf-8").splitlines():
                row = json.loads(line)
                curve = row["curve"]
                check(curve in expected_backends and curve not in logged,
                      f"{curve}: unexpected or duplicate sprint result")
                check(row["backend"] == expected_backends[curve] and
                      row["round"] == round_number and
                      row["receipt"]["submission"]["id"] == proof_ids[curve],
                      f"{curve}: sprint method or receipt mismatch")
                source_path = PureWindowsPath(row["proof"])
                check(source_path.name == f"{curve}-{round_number}-{handle}.json" and
                      source_path.parent.name in ("small", curve),
                      f"{curve}: sprint proof path")
                sprint_path = directory / "sprint" / source_path.parent.name / source_path.name
                if not sprint_path.exists():
                    check(not manifest.get("archive_sprint_proofs", False),
                          f"{curve}: archived sprint proof missing")
                    # Earlier snapshots archived the accepted proof only under
                    # daily/, with the sprint's original path in its log.
                    sprint_path = saved_proofs[curve]
                sprint_proof = read_json(sprint_path)
                public = read_json(directory / "published-bundles" /
                                   f"{proof_ids[curve]}.json")
                submitted = row["receipt"]["submission"]
                check(sprint_proof["curve_id"] == curve and
                      sprint_proof["handle"] == handle and
                      sprint_proof["message"] ==
                      f"ecdlp.live|v1|{curve}|{round_number}|{handle}" and
                      sprint_proof["beacon"]["randomness"] ==
                      public["drand"]["randomnessHex"],
                      f"{curve}: sprint proof identity")
                check(sprint_proof["public_key_compressed"] ==
                      submitted["publicKeyHex"] ==
                      public["curve"]["derivedPublicKey"]["compressedHex"] and
                      sprint_proof["signature_hex"] ==
                      submitted["signatureHex"] ==
                      public["proof"]["signatureHex"],
                      f"{curve}: sprint proof signature")
                check(sprint_proof["compute_ms"] ==
                      results_by_curve[curve]["compute_ms"] and
                      (submitted.get("computeMs") is None or
                       sprint_proof["compute_ms"] == submitted["computeMs"]),
                      f"{curve}: sprint public compute time")
                audit_signature(sprint_proof)
                subprocess.run([str(binary), "verify", str(sprint_path)],
                               check=True, capture_output=True)
                logged[curve] = row
        check(set(logged) == set(expected_backends), "sprint log coverage")
    if "first_blood" in manifest:
        overview = read_json(directory / "overview.json")
        check(overview["beacon"]["utcDate"] == date, "leaderboard snapshot date")
        leaderboard = {curve["id"]: curve for curve in overview["curves"]}
        check(len(leaderboard) == len(overview["curves"]), "duplicate leaderboard curve")
        claimed = set(manifest["first_blood"])
        check(claimed <= seen_curves, "first blood claimed for unlisted curve")
        observed = set()
        for row in results:
            first = leaderboard[row["curve"]].get("dailyFirstBlood")
            if first is not None and first["handle"] == handle and first["solveMs"] == row["site_ms"]:
                observed.add(row["curve"])
        check(observed == claimed, "first-blood set differs from public snapshot")
    return results


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifact", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    for row in audit_artifact(args.artifact.resolve(), args.binary.resolve()):
        print(f"{row['curve']}: independently verified public proof #{row['proof_id']}; "
              f"compute {row['compute_ms']} ms; site {row['site_ms']} ms")


if __name__ == "__main__":
    main()
