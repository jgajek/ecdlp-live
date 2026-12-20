# SS-68 table size in a six-curve CUDA sprint

The published [v0.7.64 Windows CUDA build](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.64), SHA-256 `0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7`, prepared separate 2²⁸- and 2²⁷-endpoint SS-68 generator tables. Each setting then completed the same eight original signed December 13–20 SS-68 targets on the RTX 4090, with 50% hash-table fill and 65,536 CUDA threads. The BN-96 search shared the GPU. These are retrospective, verified proofs and were not submitted again.

| Signed round | 2²⁸ endpoints, 6 GiB table | 2²⁷ endpoints, 3 GiB table |
| --- | ---: | ---: |
| 34772212 | 52.349 ms | 66.228 ms |
| 34801012 | 21.218 ms | 94.126 ms |
| 34829812 | 67.481 ms | 65.713 ms |
| 34858612 | 42.701 ms | 57.595 ms |
| 34887412 | 26.709 ms | 26.751 ms |
| 34916212 | 50.611 ms | 50.856 ms |
| 34945012 | 33.109 ms | 57.688 ms |
| 34973812 | 38.404 ms | 37.971 ms |
| **Median** | **40.552 ms** | **57.642 ms** |

Fresh public preparation took 41.936 and 26.384 seconds respectively, before beacon read. The smaller table was slower on six of eight paired online solves, but returns 3 GiB of device memory. This is a sprint-level trade: the [larger ECDLP-64 table](../cuda64-table29-2026-12-20/README.md) used that memory and had a lower median on seven signed targets. A [three-process rehearsal](../../validation/cuda-sprint-memory-2026-12-20/README.md) measured 3,407 MiB free with the 2²⁷ SS-68 table versus 335 MiB with 2²⁸, while BN-96 was active. The 2²⁸ SS-68 table remains the faster observed standalone setting. These samples do not predict each future collision or site arrival time.

Both archived directories include all 16 complete proofs, per-target outcomes, raw logs and run metadata. The [audit script](../../../scripts/audit_ss68_table27_2026_12_20.py) pins proof and executable hashes, checks the distinct table geometries and matching signed targets, and runs native and independent ECDSA verification. Online time starts with beacon-file read after public preparation and stops after the verified proof is saved; it excludes site submission.
