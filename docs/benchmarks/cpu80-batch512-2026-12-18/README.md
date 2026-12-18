# ECDLP-80 CPU 512-step batch comparison

The i9-14900K workstation completed a fresh 24-thread `word-seeded-negation` CPU solve of the original signed December 17 ECDLP-80 target with a 512-step compact-history batch. The RTX 4090 searched BN-96 concurrently. The target and deterministic signature match the earlier same-target runs, so this repeat proof was not submitted again.

| Complete signed solve | Fresh-process wall time | Group operations | Proof-normalized operation rate |
| --- | ---: | ---: | ---: |
| [Batch 64](../cpu80-batch64-2026-12-18/README.md) | 17,760.585 s | 2,375,464,348,748 | 133.749 M/s |
| [Batch 128](../cpu80-compact-history-2026-12-18/README.md) | 6,282.176 s | 921,025,902,733 | 146.609 M/s |
| [Batch 256](../cpu80-batch256-2026-12-18/README.md) | 6,904.484 s | 1,059,777,516,907 | 153.491 M/s |
| Batch 512 | 2,621.251 s | 417,524,235,963 | 159.284 M/s |

The 512-step batch delivered **3.774% more operations per second** than 256 steps on this signed target. Its shorter wall time also reflects a shorter random collision path; wall time alone is not a batch-size ranking. The monotonic operation-rate increase across these four completed runs supports adopting 512 steps for the 80/96-bit CPU word modes. This one target and backend do not establish future solve-time distributions or an ECDLP-96 speed gain.

The [audited result](audited-result.json) binds the executable, source archive, proof, collector report, source patch and raw log hashes. The [proof](proof.json) passed both native verification and an [independent curve/ECDSA audit](../../../scripts/audit_cpu80_batch512_2026_12_18.py). The candidate source commit was `21606ad4da75133d1c2c31a2bd6e9263be236efe`, its executable SHA-256 was `f1231d86e1e61b3fa0916492f737e7f41c92ce4711c8923d3d557577f3415e20`, and its source archive SHA-256 was `6c5bc0146e6f0c557a909d68ef017bb6be45dade487fa1463e640c57b6667c2e`.
