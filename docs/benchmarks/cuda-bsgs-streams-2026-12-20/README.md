# Dedicated CUDA streams for four small prepared solves

On the Windows 11 RTX 4090 workstation, we compared the published v0.7.67 CUDA executable with two development builds while the daily BN-96 search shared the GPU. Each process prepared all four public-generator BSGS tables, then completed and signed the same original December 20 beacon-derived ECDLP-36, ECDLP-52, SS-36, and SS-52 targets. The first candidate gave each prepared solver its own CUDA stream. The second also gave SS-36 a higher-priority stream. The 52-bit tables used 2²⁶ baby steps. These are retrospective solves of an already known target, so no duplicate proof was submitted.

| Curve | Baseline, trials 8–14 | Dedicated streams, trials 8–14 | SS-36 priority, trials 8–14 |
| --- | ---: | ---: | ---: |
| ECDLP-36 | 5.894 ms | 10.870 ms | 11.179 ms |
| ECDLP-52 | 39.410 ms | 41.242 ms | 38.865 ms |
| SS-36 | 6.973 ms | 5.909 ms | 6.660 ms |
| SS-52 | 51.364 ms | 51.195 ms | 50.934 ms |
| **Slowest proof in each four-curve batch** | **51.436 ms** | **51.195 ms** | **50.934 ms** |

Times are medians of complete post-beacon proof creation for seven runs per variant. In trials 1–7, dedicated streams appeared faster on the slowest proof (52.158 to 50.262 ms median) but regressed on SS-36 (8.432 to 12.031 ms). Rotating three variants through the run order in trials 8–14 reduced the apparent batch advantage to 0.241 ms for ordinary dedicated streams and 0.502 ms for the priority build; individual curves still moved in both directions. Across all 14 baseline/dedicated-stream pairs, the batch medians were 52.072 and 50.596 ms. The sample is one signed target repeated under changing concurrent GPU load, so it does not establish a future-target or live-site advantage. It also does not reproduce the full six-curve midnight residency with ECDLP-64 and SS-68.

All **144** proof files passed independent ECDSA checks and `v0.7.67 ecdlp.exe verify`. The [CI audit](../../../scripts/audit_cuda_bsgs_streams_2026_12_20.py) repeats those checks, compares every archived proof and outcome with its pinned SHA-256, and verifies the reported medians. The [results manifest](results.json) records each proof and outcome SHA-256, preparation and online timers, curve, variant and trial, as well as the exact executable hashes. The [evidence archive](signed-evidence.tar.gz) contains every signed proof and corresponding outcome JSON. Every variant of each curve has the identical signed beacon, target, handle, and signature, so this measures implementation scheduling on a fixed target rather than collision randomness.

The small [dedicated-stream source patch](dedicated-streams.patch) and [SS-36 priority source patch](ss36-priority.patch) preserve the two rejected implementations against the v0.7.67 source for reproduction.

**Decision:** keep the released shared-stream implementation. The observed gains are too small and unstable to justify extra CUDA stream management or a change to the live sprint. Revisit only with independent signed targets and full six-curve co-residency.
