# SS-128 warm descent-runtime comparison

Two complete signed solves of the same December 20 SS-128 target ran on the RTX 4090 workstation's i9-14900K CPU, using 16 threads and the same certified field-log database and recursive descent workspace. Both produced the same public key, scalar-dependent signature, and proof fields apart from the timer. Their field-log telemetry reports zero new trials: this target was already cached by the daily run. The comparison isolates pre-beacon runtime setup; it does **not** measure a fresh individual-log descent or a representative new-target solve.

| Variant | Executable SHA-256 | Total process interval | Post-beacon `compute_ms` |
| --- | --- | ---: | ---: |
| Released v0.7.60 | `3782664602182eb7df7ed23437cf5f47494f386ac2efc8bd49eb86b5cc076506` | 168.908 s | 1,628 ms |
| Preconfigured runtime candidate | `d4d6ecb17183e3c1a85015986fbd57d60523009877f1eb3362dd2ccc7c6a5436` | 166.943 s | 52 ms |

The candidate builds and validates the descent runtime during `--preload-field-logs`, before reading the signed beacon. It keeps the verified runtime and its workspace lock through the beacon wait. The released binary instead rebuilt that runtime after the beacon. In this matched cached-target comparison, 1,576 ms moved off the target clock; both variants still spent about 167–169 seconds overall, mostly replaying certified precomputation. The total-process difference is one observation and does not establish a throughput gain. A fresh signed target and a live midnight run are still needed to measure the effect on a competitive submission.

The [baseline result](baseline-result.json), [candidate result](candidate-result.json), proofs and raw stdout/stderr logs are retained here. Run `python scripts/audit_ss128_runtime_preload_2026_12_20.py --binary PATH_TO_ECDLP` from the repository root to check the proof signatures independently, replay the native verifier, compare the full signed solutions, and verify the timers, field-log identity and zero-trial cache reuse.
