# ECDLP-80 compact cycle-history comparison

The i9-14900K workstation completed three fresh CPU solves of the same original signed December 17 ECDLP-80 target for `jgajek`. All used 24 threads and `word-seeded-negation` while BN-96 searched on the RTX 4090. The newest candidate stores only the point coordinates needed for short-cycle detection; exact coefficient histories remain in collision replay. Its source was commit `f846847` (equivalent word-backend source in local commit `9edfaad`). The three proofs reproduce the same signed beacon, public key and deterministic signature as the previously accepted CUDA proof, so none was submitted again.

| Complete signed solve | Fresh-process wall time | Group operations | Proof-normalized operation rate |
| --- | ---: | ---: | ---: |
| [Tagged v0.7.45 baseline](../daily-2026-12-17/cpu80-baseline/results.json) | 16,618.663 s | 2,318,474,977,279 | 139.510 M/s |
| [History-copy avoidance](../cpu80-history-copy-2026-12-18/README.md) | 4,735.999 s | 690,626,447,754 | 145.825 M/s |
| [Compact cycle history](audited-result.json) | 6,282.176 s | 921,025,902,733 | 146.609 M/s |

The compact candidate's observed operation rate was **0.538% higher** than history-copy avoidance on this one signed target. Its longer wall time reflects 1.33 times more operations before a random collision; it is not evidence of a slower search algorithm. The baseline had an 18,000-second cap and the two candidates had 21,600-second caps; all completed before their caps. More complete signed targets are needed to distinguish a repeatable throughput gain from machine variation or to estimate solve-time distributions.

The [audited result](audited-result.json) binds the exact binary, proof, report, source patch and log hashes. The [candidate proof](proof.json), [raw collector report](collector-result.json), [solver logs](solve.stderr.log), [source patch](candidate.patch), and [independent audit script](../../../scripts/audit_cpu80_compact_history_2026_12_18.py) are archived. Both the released native verifier and an independent curve/ECDSA auditor pass. The compact candidate binary SHA-256 is `95a433469077b9330c6eb965b06b5f07db2f008bf4da2cc77e26aa5d8a465a50`.
