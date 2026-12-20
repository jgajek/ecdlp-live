# ECDLP-64 compact CUDA table size on the RTX 4090

The published [v0.7.64 Windows CUDA build](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.64), SHA-256 `0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7`, separately prepared 2²⁸- and 2²⁹-endpoint public-generator tables. Each preparation was followed by complete solves of the same seven original signed December 14–20 ECDLP-64 beacons on the RTX 4090. Both runs used 50% hash-table fill and 65,536 CUDA threads. The ongoing BN-96 CUDA search shared the GPU in both series. These retrospective proofs were verified and saved, not submitted again.

| Signed round | 2²⁸ endpoints, 6 GiB table | 2²⁹ endpoints, 12 GiB table |
| --- | ---: | ---: |
| 34801012 | 186.192 ms | 185.297 ms |
| 34829812 | 229.266 ms | 228.715 ms |
| 34858612 | 160.189 ms | 37.145 ms |
| 34887412 | 117.758 ms | 116.752 ms |
| 34916212 | 267.523 ms | 122.426 ms |
| 34945012 | 43.825 ms | 29.326 ms |
| 34973812 | 93.453 ms | 94.706 ms |
| **Median** | **160.189 ms** | **116.752 ms** |

Public preparation took 68.346 and 125.779 seconds, respectively, before reading a beacon. Six paired online solves were faster with the larger table, though three differences were about one millisecond or less. Only seven signed targets and one randomized search per setting were measured. The 27.1% lower median is an observed sample result, not a predicted speedup or a live site-clock result. The larger table needs another 6 GiB of GPU memory; its coexistence with the other midnight sprint tables must be validated before changing the live configuration.

The two archived directories contain all 14 proofs, per-target outcomes, raw process logs and run metadata. The [audit script](../../../scripts/audit_cuda64_table29_2026_12_20.py) pins the proof and executable hashes, checks both table geometries and every original signed target, compares matched proof identities, and runs native and independent ECDSA verification. `online_elapsed_seconds` includes signed-beacon read, target derivation, CUDA search, signing and durable proof output after public preparation. It excludes site submission and the earlier table build.
