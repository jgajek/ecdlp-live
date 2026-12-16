"""Check archived RTX CUDA orbit-kernel correctness and resource evidence."""

import hashlib
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs" / "validation" / "cuda-cubic-prefix7-2026-12-16"
MANIFEST = json.loads((EVIDENCE / "validation.json").read_text(encoding="utf-8"))
CURVES = ("ecdlp-36", "ecdlp-52", "ecdlp-64", "ecdlp-80", "ecdlp-96",
          "ss-36", "ss-52", "ss-68", "bn-96")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def log(key):
    entry = MANIFEST["logs"][key]
    data = (EVIDENCE / entry["path"]).read_bytes()
    require(hashlib.sha256(data).hexdigest() == entry["sha256"], f"{key} digest changed")
    return data.decode("utf-8-sig")


def run():
    require(MANIFEST["schema"] == "ecdlp-live/cuda-cubic-prefix-validation/v1", "wrong schema")
    require(MANIFEST["passed_cuda_curves"] == len(CURVES), "wrong CUDA curve count")
    require(MANIFEST["actual_bn96_solve_completed"] is False, "unsupported solve claim")
    require(MANIFEST["performance_claim"] is False, "unsupported performance claim")
    release = json.loads(log("release_stdout"))
    candidate = json.loads(log("candidate_stdout"))
    require(release["curves"] == list(CURVES) and candidate["curves"] == list(CURVES),
            "CUDA curve catalog changed")
    require(release["name"] == candidate["name"] == "NVIDIA GeForce RTX 4090", "wrong GPU")
    require(release["binary_architecture"] == candidate["binary_architecture"] == 89,
            "wrong GPU architecture")
    for key, before, after in (("cubic_orbit_registers_per_thread", 62, 63),
                               ("negation_orbit_registers_per_thread", 70, 70)):
        require(release[key] == before and candidate[key] == after, f"wrong {key}")
    require(MANIFEST["released_cubic_registers"] == 62
            and MANIFEST["candidate_cubic_registers"] == 63
            and MANIFEST["released_negation_registers"] == 70
            and MANIFEST["candidate_negation_registers"] == 70, "wrong resource summary")
    for key in ("local_bytes_per_thread", "cubic_orbit_local_bytes_per_thread",
                "negation_orbit_local_bytes_per_thread"):
        require(release[key] == candidate[key] == MANIFEST["local_bytes_per_thread"] == 0,
                f"kernel spilled local memory: {key}")
    for key in ("kernel", "registers_per_thread", "prefix_bytes_per_state", "ptx_version"):
        require(release[key] == candidate[key], f"unexpected change in {key}")
    stderr = log("release_stderr")
    require(log("candidate_stderr") == stderr, "CUDA self-test output changed")
    for curve in CURVES:
        require(f"{curve}: hardware arithmetic, initial-state dimensions and batch self-test passed"
                in stderr, f"missing self-test for {curve}")
    require("CUDA session reuse, thread turnover and independent assignment buffers passed" in stderr,
            "session checks missing")
    print("RTX 4090 cubic-prefix resource and nine-curve self-test evidence passed")


if __name__ == "__main__":
    run()
