# ECDLP-80 seeded-negation history-copy comparison

The i9-14900K workstation completed two fresh CPU solves of the same original signed December 17 ECDLP-80 target for `jgajek`. Both used 24 threads and `word-seeded-negation`; BN-96 continued on the RTX 4090. The baseline was tagged v0.7.45. The candidate used the v0.7.49 development binary built from source commit `0f44e46`, which avoids copying the entire batch of walks before each negation-history step. Both proofs have the same signed beacon, public key and deterministic signature as the previously accepted CUDA target, so neither was submitted again.

| Full signed solve | Workstation wall time | Proof operations | Proof-normalized operation rate |
| --- | ---: | ---: | ---: |
| [Baseline](../daily-2026-12-17/cpu80-baseline/results.json) | 16,618.663 s | 2,318,474,977,279 | 139.510 M/s |
| [History-copy candidate](audited-result.json) | 4,735.999 s | 690,626,447,754 | 145.825 M/s |

The candidate's observed operation rate was **4.526% higher**. Its much shorter wall time chiefly reflects a random collision path that used 3.36 times fewer operations; it does not establish a 3.5-fold algorithmic speedup. This is one signed target per binary, and the baseline and candidate had 18,000 s and 21,600 s caps respectively; both completed well before their caps. More original signed targets would be needed to estimate the typical throughput gain or solve-time distribution.

The [audited result](audited-result.json) pins both exact binary and proof hashes, logs and timers. The [candidate proof](proof.json), [raw collector report](collector-result.json), [solver log](solve.stderr.log), and [independent audit script](../../../scripts/audit_cpu80_history_copy_2026_12_18.py) are archived. The released native verifier and independent curve/ECDSA audit pass for both candidate and baseline. The candidate binary SHA-256 is `b64f196b526eb223e71641fc2e1992b8afd925c51a39e46befa76f06de2de666`; the baseline is `7b69c39bfd0823f4020883c9666489ffd2db9fe237288bc711fdc6d8799326e1`.
