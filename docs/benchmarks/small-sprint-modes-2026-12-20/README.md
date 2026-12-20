# Four small curves: mixed CPU/CUDA versus all CUDA

The published [v0.7.64 Windows CUDA executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.64), SHA-256 `0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7`, completed both `record-sprint --cuda-52 --cuda-52-baby-bits 26` and `record-sprint --cuda-small-curves --cuda-52-baby-bits 26` against the same seven original signed December 14–20 beacons on the Windows 11 RTX 4090 workstation. The mixed mode uses four CPU threads each for ECDLP-36 and SS-36 and CUDA for ECDLP-52 and SS-52. The all-CUDA mode uses 32,768 GPU threads for all four. The ongoing BN-96 CUDA search shared the GPU. These were retrospective dry runs: all 56 proofs were saved and verified, with no duplicate submissions.

| Curve | Mixed CPU/CUDA median | All-CUDA median |
| --- | ---: | ---: |
| ECDLP-36 | 14.891 ms | **5.408 ms** |
| SS-36 | **16.917 ms** | 22.878 ms |
| ECDLP-52 | **42.589 ms** | 47.724 ms |
| SS-52 | 46.639 ms | **43.305 ms** |

These are medians of seven complete **post-beacon proof intervals** per curve and mode. Each interval includes signed-beacon reading, target derivation, search, signing and durable proof output. Public preparation took 0.661 seconds for mixed and 0.811 seconds for all CUDA, before the beacons. Neither series includes site submission or measures a live midnight arrival. CPU 36-bit rho uses randomized walks, while GPU BSGS uses prepared tables; the small sample does not establish a stable expected-time ranking for every curve. The mixed mode does not release the two 52-bit GPU tables, which dominate its VRAM use. We retain the all-CUDA live sprint configuration because it is substantially faster on ECDLP-36 in this sample without adding GPU memory, while the other medians differ by only a few milliseconds.

The `mixed/` and `gpu/` directories retain each proof and outcome, and the raw stderr logs identify the prepared modes. The [audit](../../../scripts/audit_small_sprint_modes_2026_12_20.py) pins the raw evidence tree, matches every signed target and proof across modes, checks all 56 proofs with the native verifier and independent ECDSA/curve arithmetic, and recomputes the medians. Run `python scripts/audit_small_sprint_modes_2026_12_20.py --binary PATH_TO_ECDLP` from the repository root.
