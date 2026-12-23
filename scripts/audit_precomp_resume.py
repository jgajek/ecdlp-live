"""Audit the archived signed proof and GPU precomputation recovery control."""

import hashlib
import json
import os
import subprocess
from pathlib import Path

from audit_ecdsa import audit, require


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs" / "validation-precomp-resume-2026-12-23"
EXE = ROOT / "target" / "release" / ("ecdlp.exe" if os.name == "nt" else "ecdlp")


def text(name):
    return (EVIDENCE / name).read_text(encoding="utf-8")


def result(name):
    return json.loads(text(name))


def main():
    second, third = text("second.stderr"), text("third.stderr")
    require("Recovered partial public generator table: 9435/2097152" in second,
            "second process did not recover its first partial table")
    require("Saved partial public generator table: 18733/2097152" in second,
            "second process did not advance its partial table")
    require("Recovered partial public generator table: 9435/2097152" in third,
            "damaged newer state was not bypassed for the older checkpoint")
    require("Saved partial public generator table: 18733/2097152" in third,
            "fallback process did not advance the recovered table")

    require("Saved partial public generator table: 9450/65536" in text("finish-first.stderr"),
            "small control did not publish a partial table")
    require("Recovered partial public generator table: 9450/65536" in text("finish-second.stderr"),
            "small control did not recover the partial table")
    finished = result("finish-second.stdout")
    require(finished["curve"] == "ecdlp-36" and finished["stored_endpoints"] == 65536,
            "wrong completed control table")
    require(finished["cache_verified"] and not finished["cache_loaded"],
            "completed control table was not built and verified")

    require("Saved partial public generator table: 6/256" in text("p96-first.stderr"),
            "ECDLP-96 small partial table missing")
    p96 = result("p96-second.stdout")
    reload = result("p96-reload.stdout")
    require(p96["curve"] == reload["curve"] == "ecdlp-96", "wrong P96 curve")
    require(p96["stored_endpoints"] == reload["stored_endpoints"] == 256,
            "wrong P96 table geometry")
    require(p96["cache_verified"] and reload["cache_verified"] and reload["cache_loaded"],
            "P96 table build or fresh-process reload was not verified")
    require("Saved partial public generator table: 901/536870912" in text("p96-full-first.stderr"),
            "full-size P96 snapshot missing")
    require("Recovered partial public generator table: 901/536870912" in text("p96-full-second.stderr"),
            "full-size P96 snapshot not recovered")
    require("Saved partial public generator table: 2249/536870912" in text("p96-full-second.stderr"),
            "full-size P96 alternate slot not advanced")

    signed = result("signed.stdout")
    require(signed["curve"] == "ecdlp-36" and signed["round"] == 35060212,
            "wrong original signed control target")
    require(signed["cache_loaded"] and signed["table_reused"] and not signed["submitted"],
            "signed control did not use the reloaded table without submission")
    raw = (EVIDENCE / "proof.json").read_bytes()
    require(hashlib.sha256(raw).hexdigest() ==
            "808e483b687603744c9b8cfe12616609a5bf0f9997b4b59cd0d61c84be180e67",
            "signed control proof changed")
    proof = json.loads(raw)
    audit(proof)
    subprocess.run([str(EXE), "verify", str(EVIDENCE / "proof.json")],
                   check=True, capture_output=True)
    print("CUDA partial-table recovery and signed original-curve proof passed independent audit")


if __name__ == "__main__":
    main()
