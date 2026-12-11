# RTX 4090 workstation: CPU algorithm comparison on daily targets

The Windows 11 x64 workstation used its Intel Core i9-14900K CPU; the RTX 4090 was present but unused for these cases. The binary was the exact published [v0.7.9 Windows CUDA executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.9), SHA-256 `fb5ecf4495ea6f6812cad0be8aa98e488ad49dc73160337bdab1965ca2718477`.

All **36 runs completed an original signed daily challenge** from December 9, 10 or 11 UTC. Each curve/method pair used the same three targets, one fresh process and directory per case, and serial execution. Wall time includes launch, beacon and target preparation, search, signing and proof output. The published v0.7.9 verifier and an independent Python curve, subgroup and ECDSA audit passed for every proof. The cases used the test handle `METHOD_BENCH` and were not submitted. The [raw measurements, executable hash and all signed proofs](benchmarks/cpu-methods-2026-12-11-v0.7.9-release/results.json) are retained.

| Curve | CPU threads | `native` median | `crandall` median | `mov` median |
| --- | ---: | ---: | ---: | ---: |
| `ecdlp-36` | 4 | 0.289 s | 0.351 s | — |
| `ecdlp-52` | 16 | 1.392 s | 2.234 s | — |
| `ecdlp-64` | 12 | 12.578 s | 86.372 s | — |
| `ss-36` | 4 | 0.468 s | 0.335 s | 0.293 s |
| `ss-52` | 12 | 1.549 s | 3.952 s | 2.505 s |

These medians can be compared with the same machine's three-day [`auto` thread sweep](benchmarks-2026-12-11-v0.7.9-workstation-cpu.md). `native` has the lowest observed ECDLP-64 median; `auto` leads the other four curves. Three random targets are a small sample. Search luck, scheduling, caches, power and background load were uncontrolled, so a narrow median difference does not prove a universal method ranking. The [CUDA actual-solve record](benchmarks-2026-12-11-v0.7.9-cuda.md) uses one December 11 target per curve and is identified separately in the [current comparison](benchmarks.md).

To reproduce the method sweep on the workstation, use `scripts/benchmark-workstation-methods.ps1` with the exact release binary and signed beacon fixtures. `scripts/publish_workstation_methods.py` rejects missing, duplicate, mismatched or unverified cases and reruns the independent and native proof checks before publishing.
