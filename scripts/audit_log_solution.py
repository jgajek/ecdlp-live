"""Independently check every affine residual in a verified NFS log system.

Run audit_log_system.py on the directory first. This checks a solution to that
equation system; it does not certify field logs or solve a curve challenge.
"""

import argparse
import hashlib
import json
from pathlib import Path


def read(path, limit):
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    if len(raw) > limit:
        raise ValueError(f"oversized input: {path}")
    return json.loads(raw)


def polynomial(context):
    witness = context["unit_maps"]
    if witness["schema"] == "ecdlp-participant/sieve-unit-class/v1":
        return witness["source"]["manifest"]["factor_base"]["polynomial"]
    if witness["schema"] == "ecdlp-participant/sieve-unit-maps/v1":
        return witness["polynomial"]
    raise ValueError("unknown unit-witness schema")


def hexadecimal(value):
    if not isinstance(value, str) or not value or value != format(int(value, 16), "x"):
        raise ValueError("noncanonical hexadecimal value")
    return int(value, 16)


def audit(directory, certificate_path):
    system = read(directory / "system.json", 256 * 1024 * 1024)
    context = read(directory / "log-context.json", 256 * 1024 * 1024)
    certificate = read(certificate_path, 64 * 1024 * 1024)
    digest = hashlib.sha256(json.dumps(system, separators=(",", ":")).encode()).hexdigest()
    if certificate["schema"] != "ecdlp-participant/sieve-linear-certificate/v1" or certificate["mode"] != "solve":
        raise ValueError("expected an affine linear certificate")
    if certificate["system_sha256"] != digest or certificate["curve"] != system["curve"]:
        raise ValueError("solution identity does not match system")
    if system["curve"] != polynomial(context)["curve"] or system["columns"] != len(context["columns"]):
        raise ValueError("system/context mismatch")
    modulus = hexadecimal(polynomial(context)["subgroup_order"])
    vector = [hexadecimal(value) for value in certificate["vector"]]
    if len(vector) != system["columns"] or any(value >= modulus for value in vector):
        raise ValueError("solution vector has wrong dimension or range")
    if system["rhs"] is None or len(system["rows"]) != len(system["rhs"]):
        raise ValueError("missing or malformed affine right-hand side")
    for index, (row, rhs) in enumerate(zip(system["rows"], system["rhs"])):
        total = 0
        for column, coefficient in row:
            if not isinstance(column, int) or not 0 <= column < len(vector):
                raise ValueError(f"bad column in row {index}")
            value = hexadecimal(coefficient) if isinstance(coefficient, str) else coefficient
            total += value * vector[column]
        if total % modulus != hexadecimal(rhs):
            raise ValueError(f"nonzero affine residual in row {index}")
    return {"valid": True, "curve": system["curve"], "rows": len(system["rows"]), "columns": len(vector), "system_sha256": digest}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("certificate", type=Path)
    args = parser.parse_args()
    print(json.dumps(audit(args.directory, args.certificate)))
