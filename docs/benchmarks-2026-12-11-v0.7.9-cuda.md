# December 11 UTC v0.7.9 RTX 4090 actual daily solves

The [published Windows CUDA v0.7.9 archive](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.9) solved six original December 11 UTC daily challenges on a Windows 11 workstation with one NVIDIA GeForce RTX 4090 (24 GiB, compute capability 8.9, driver 610.88). The downloaded archive SHA-256 was `87cae9719b371ed519220db689c402378d116daeb95099bc3cf92c959f3628cf`, matching the release's `SHA256SUMS`. The packaged executable SHA-256 was `fb5ecf4495ea6f6812cad0be8aa98e488ad49dc73160337bdab1965ca2718477`; `SOURCE.txt` identifies merged commit `f27f4f44e723b526abc22f56ebd5f990d850f5a7`.

The GPU self-test passed on all seven CUDA-supported curve kernels before timing. The machine had an NVIDIA driver but no CUDA toolkit; the solves used SHA-256-verified NVIDIA NVRTC 12.9.86 runtime DLLs from the official `nvidia-cuda-nvrtc-cu12` Windows package in a process-local `PATH`. Each case launched a fresh client process with 32,768 GPU walk threads, the signed daily beacon and the explicit `CUDA_CHECK` test handle. Wall time starts before client launch and includes setup, search, signing and proof output. The five smaller cases had 120-second budgets; ECDLP-80 had a one-hour budget. Every proof passed native verification on the workstation, the published v0.7.9 CPU verifier on the laptop, and an independent Python curve, subgroup and ECDSA audit. These benchmark runs were not submitted.

| Curve | Complete solve wall time |
| --- | ---: |
| `ecdlp-36` | 7.283 s |
| `ecdlp-52` | 19.235 s |
| `ecdlp-64` | 17.431 s |
| `ecdlp-80` | 301.138 s (5 m 1 s) |
| `ss-36` | 7.095 s |
| `ss-52` | 9.585 s |

The [raw reports and signed proofs](benchmarks/gpu-2026-12-11-v0.7.9-release/results.json) retain exact timings, executable identity and proof hashes. One random target per curve does not establish a GPU throughput ranking or a guaranteed time for another round. The [same-day CPU record](benchmarks-2026-12-11-v0.7.9.md) is a different machine and backend; its timings are shown separately because CPU and GPU startup costs differ substantially. ECDLP-96 did not receive a complete within-hour GPU solve and has no solve-time claim.
