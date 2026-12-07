"""Compare proved native cofactorization methods on the same synthetic inputs.

This is a small, reproducible baseline comparison, not an NFS throughput claim.
Every saved result, including incomplete results, is independently audited.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import time

from audit_cofactor import audit, prime64


def processor():
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
            return winreg.QueryValueEx(key, "ProcessorNameString")[0]
    except (ImportError, OSError):
        return platform.processor()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--baseline", type=Path, help="Optional previous native rho executable")
    parser.add_argument("--directory", required=True, type=Path, help="Fresh output directory")
    parser.add_argument("--work", type=int, default=10000000)
    parser.add_argument("--seconds", type=int, default=2)
    parser.add_argument("--ecm-b1", type=int, default=2000)
    parser.add_argument("--ecm-b2", type=int, default=20000)
    parser.add_argument("--ecm-curves", type=int, default=64)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    baseline = args.baseline.resolve(strict=True) if args.baseline else None
    args.directory.mkdir(parents=True, exist_ok=False)
    methods = ["rho", "auto", "ecm"] + (["baseline"] if baseline else [])
    report = dict(schema="ecdlp-participant/cofactor-comparison/v1", processor=processor(),
                  logical_cpus=os.cpu_count(), platform=platform.platform(),
                  binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                  baseline_sha256=hashlib.sha256(baseline.read_bytes()).hexdigest() if baseline else None,
                  settings=dict(work=args.work, seconds=args.seconds, b1=args.ecm_b1,
                                b2=args.ecm_b2, curves=args.ecm_curves),
                  limits="Serial subprocesses; wall includes startup, setup, prime proofs, verification and output. Host load is uncontrolled. Synthetic prime products only; no comparison to optimized GMP-ECM or NFS throughput.",
                  rows=[])
    for bits in (32, 36, 40, 44, 48):
        p = (1 << (bits-1)) + 3
        while not prime64(p):
            p += 2
        number = p*((1 << 89)-1)
        for seed in (42, 43, 44):
            offset = (bits+seed) % len(methods)
            for method in methods[offset:] + methods[:offset]:
                name = f"p{bits}-seed{seed}-{method}"
                path = args.directory/(name+".json")
                executable = baseline if method == "baseline" else binary
                command = [str(executable), "sieve", "cofactor", "--number", str(number),
                           "--seed", str(seed), "--work", str(args.work), "--seconds", str(args.seconds),
                           "--out", str(path.resolve())]
                if method != "baseline":
                    command += ["--method", method, "--ecm-b1", str(args.ecm_b1),
                                "--ecm-b2", str(args.ecm_b2), "--ecm-curves", str(args.ecm_curves)]
                started = time.perf_counter()
                result = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                                        timeout=args.seconds+30, check=True)
                wall = (time.perf_counter()-started)*1000
                certificate = json.loads(path.read_text(encoding="utf-8"))
                checked = audit(certificate)
                native = json.loads(result.stdout)
                if native["complete"] != checked["complete"] or int(certificate["number"]) != number:
                    raise ValueError("native report/input identity mismatch")
                if checked["complete"] and [(int(f["prime"]), f["exponent"]) for f in certificate["factors"]] != [(p, 1), ((1 << 89)-1, 1)]:
                    raise ValueError("incorrect complete factorization")
                report["rows"].append(dict(method=method, small_factor_bits=bits, seed=seed,
                                           number=str(number), whole_process_ms=round(wall, 3),
                                           checked=checked, native=native, certificate=path.name))
                (args.directory/"report.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    summary = {}
    for method in methods:
        rows = [r for r in report["rows"] if r["method"] == method]
        summary[method] = dict(attempts=len(rows), complete=sum(r["checked"]["complete"] for r in rows),
                               total_process_ms=round(sum(r["whole_process_ms"] for r in rows), 3),
                               median_process_ms=round(statistics.median(r["whole_process_ms"] for r in rows), 3))
    report["summary"] = summary
    (args.directory/"report.json").write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
