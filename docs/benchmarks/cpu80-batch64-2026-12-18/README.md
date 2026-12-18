# ECDLP-80 CPU 64-step batch comparison

The i9-14900K workstation completed a fresh 24-thread CPU solve of the original signed December 17 ECDLP-80 target with a 64-step `word-seeded-negation` batch. The RTX 4090 was searching BN-96 concurrently. The signed target and recovered deterministic signature match the earlier [256-step solve](../cpu80-batch256-2026-12-18/README.md), so this repeat proof was not submitted again.

| Complete signed solve | Fresh-process wall time | Group operations | Proof-normalized operation rate |
| --- | ---: | ---: | ---: |
| Compact history, batch 256 | 6,904.484 s | 1,059,777,516,907 | 153.491 M/s |
| Compact history, batch 64 | 17,760.585 s | 2,375,464,348,748 | 133.749 M/s |

The 64-step batch delivered **12.862% fewer operations per second** on this target. Its much longer solve time also reflects a longer random collision path; elapsed time alone is not a batch-size comparison. The 256-step run remains preferable to this 64-step candidate on the available complete-solve evidence. A later [512-step comparison](../cpu80-batch512-2026-12-18/README.md) finished at a higher operation rate and became the new default. These single-target results do not establish a distribution of future solve times.

The [audited result](audited-result.json) binds the exact executable, archived proof, collector report, source patch and raw log hashes. The [proof](proof.json) passed both the native verifier and an [independent curve/ECDSA audit](../../../scripts/audit_cpu80_batch64_2026_12_18.py). The candidate was built from source commit `412ebdc0604dc7dffa967376e2e85fd2d2afc838`, with executable SHA-256 `3f5df4df6e09bb39b161734d24b37434d71604a361ba10de5e908d221de4a94b`. Its source archive SHA-256 was `ca06e865e59d43f93e5b5c285e292fd9388b4385122244b5b7e91019042b9988`.
