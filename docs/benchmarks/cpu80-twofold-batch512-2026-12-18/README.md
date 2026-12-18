# ECDLP-80 CPU combined two-fold reduction and 512-step batch

The i9-14900K workstation completed a fresh 24-thread `word-seeded-negation` CPU solve of the original signed December 17 ECDLP-80 target. This run combined the two-fold Crandall field reduction with the 512-step compact-history batch. The RTX 4090 searched BN-96 concurrently. Its target and deterministic signature match both earlier controls. This repeat proof was saved without submitting the same handle and target again.

| Complete signed solve | Wall time | Operations | Operations per wall second |
| --- | ---: | ---: | ---: |
| [512-step batch, prior reduction](../cpu80-batch512-2026-12-18/README.md) | 2,621.251 s | 417,524,235,963 | 159.284 M/s |
| [Two-fold reduction, 256-step batch](../cpu80-twofold-2026-12-18/README.md) | 5,060.273 s | 858,541,559,503 | 169.663 M/s |
| **Two-fold reduction, 512-step batch** | 6,215.013 s | 1,094,918,753,548 | **176.173 M/s** |

The combined build increased proof-normalized operation rate by **10.603%** over the older 512-step build and **3.837%** over the two-fold 256-step build on this signed target. Complete wall time was longer because this run followed a longer random collision path. The result supports combining the two production changes for ECDLP-80; one target does not establish a future solve-time distribution or an ECDLP-96 speed gain.

The [audited result](audited-result.json) binds the exact source archive, executable, proof, collector report and raw logs. The [proof](proof.json) passed the exact candidate executable's verifier and an [independent curve/ECDSA audit](../../../scripts/audit_cpu80_twofold_batch512_2026_12_18.py). The source commit was `4e3f962725f9abcab198f7049be233e46a86f9db`, its executable SHA-256 was `14a3aea9a5b4ab25bfe06f89774e3468e80fc0c1ae6b12a52f4298bf0429a962`, and its source archive SHA-256 was `6a5095ffc32d5c2d4756f743b129e49f2b311003befae31e534e001af1ed565c`. The development executable still reported `ecdlp 0.7.52`; the code was subsequently released as v0.7.53.

To repeat the audit with that exact executable and optional source ZIP, run `python scripts/audit_cpu80_twofold_batch512_2026_12_18.py --binary PATH_TO_CANDIDATE_EXE --candidate-binary PATH_TO_CANDIDATE_EXE --source PATH_TO_SOURCE_ZIP`. CI uses the current trusted verifier against the archived proof; `--candidate-binary` additionally checks the exact benchmark executable's hash. The auditor rejects changed artifact hashes, mismatched signed targets and invalid ECDSA proofs.
