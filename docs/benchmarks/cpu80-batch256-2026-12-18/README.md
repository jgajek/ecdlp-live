# ECDLP-80 CPU batch-size comparison

The i9-14900K workstation completed a fresh CPU solve of the original signed December 17 ECDLP-80 target using a 256-step word-backend batch. It used 24 threads and `word-seeded-negation` while the RTX 4090 searched BN-96. The candidate stacks the compact cycle-history change with a 128-to-256 batch-size change. Both this proof and the [compact-history 128-step proof](../cpu80-compact-history-2026-12-18/README.md) reproduce the same signed target and deterministic signature as the previously submitted CUDA proof, so this one was not submitted again.

| Complete signed solve | Fresh-process wall time | Group operations | Proof-normalized operation rate |
| --- | ---: | ---: | ---: |
| Compact history, batch 128 | 6,282.176 s | 921,025,902,733 | 146.609 M/s |
| Compact history, batch 256 | 6,904.484 s | 1,059,777,516,907 | 153.491 M/s |

The batch-256 rate was **4.694% higher** in this single comparison. Its longer wall time reflects a longer random collision path, not lower throughput. The previous run had a 21,600-second cap and this run a 43,200-second cap; both finished within their budgets. Automatic backend routing is unchanged. The speed observation applies only to the ECDLP-80 seeded-negation mode tested here. A later [64-step batch](../cpu80-batch64-2026-12-18/README.md) completed on the same signed target at a lower proof-normalized rate, while the [512-step batch](../cpu80-batch512-2026-12-18/README.md) finished at a higher rate and became the new default.

The [audited result](audited-result.json) binds the exact binary, proof, collector report, source patch, and raw log hashes. The [proof](proof.json), [collector report](collector-result.json), [solver log](solve.stderr.log), and [source diff](candidate.patch) are archived. Both the native verifier and an [independent curve/ECDSA audit](../../../scripts/audit_cpu80_batch256_2026_12_18.py) pass. The candidate was built from commit `8abb266fe118fff155315eceded568e6c4034325`; its executable SHA-256 is `d339d42a9f628980ea2645125ea49bed434a723862b12a592dbc47dccce700ff`.
