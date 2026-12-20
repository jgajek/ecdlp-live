# ECDLP-64 compact public-generator table

On the RTX 4090 workstation, released v0.7.62 and a candidate with two-word ECDLP-64 scalar rows each built a 2²⁸-endpoint public table, then independently solved the same seven original signed December 14–20 targets. Both used 65,536 GPU threads, DP9, 50% table fill and the same prepared generator walk. The ongoing BN-96 CUDA search shared the GPU. No repeated proof was submitted to the site.

| Signed round | Released 96-bit row, 50% fill | Compact 64-bit row, 50% fill | Compact row, 75% fill |
| --- | ---: | ---: | ---: |
| 34801012 | 188 ms | 182 ms | 225 ms |
| 34829812 | 229 ms | 224 ms | 276 ms |
| 34858612 | 160 ms | 157 ms | 192 ms |
| 34887412 | 119 ms | 112 ms | 138 ms |
| 34916212 | 266 ms | 260 ms | 143 ms |
| 34945012 | 39 ms | 41 ms | 49 ms |
| 34973812 | 88 ms | 89 ms | 112 ms |
| **Median** | **160 ms** | **157 ms** | **143 ms** |

The ECDLP-64 subgroup order fits in 64 bits, so the table value needs two 32-bit words instead of three. With 2²⁹ hash slots, keys and values occupy **6 GiB rather than 8 GiB**. Public-table preparation took 57.958 s for the released binary and 57.829 s for the candidate. The 3 ms online median difference in this small sequential series is not reliable evidence of a speedup; the supported gain is 2 GiB less device memory for this table size. This may help co-resident GPU workloads, but a larger-table complete-solve comparison remains unmeasured.

A third run filled the same compact table to 75% using the same seven original signed beacons. Preparation took 91.206 s. Six paired solves became 8–52 ms slower; the fifth target became 117 ms faster. Its column median is 143 ms versus 157 ms at 50%, despite six of seven pairs slowing. That mixed result does not establish which fill level has the better expected solve time. The 50% default remains in place pending a larger signed-target sample.

The [audit script](../../../scripts/audit_cuda64_compact_2026_12_20.py) pins both executable SHA-256 hashes and all 21 series proof hashes. It checks the original signed target, independent ECDSA signature, native verifier, table geometry and raw result timers for every proof. The original single-target released-baseline validation, process metadata and stdout/stderr logs are archived alongside the three series. The candidate passed `cuda-check` on the RTX 4090 before the series.
