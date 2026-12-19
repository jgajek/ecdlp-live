# ECDLP-80 CPU 1024-step batch

The Windows 11 i9-14900K workstation completed a fresh 24-thread `word-seeded-negation` solve of the original signed December 17 ECDLP-80 target. This development build used the released two-fold Crandall reduction and a 1024-step compact-history batch. Its target, handle and deterministic signature match the prior 512-step control. The RTX 4090 was searching BN-96 concurrently. This repeat proof was saved locally to avoid submitting the same handle and target twice.

| Complete signed solve | Wall time | Operations | Operations per wall second |
| --- | ---: | ---: | ---: |
| [Two-fold reduction, 512-step batch](../cpu80-twofold-batch512-2026-12-18/README.md) | 6,215.013 s | 1,094,918,753,548 | 176.173 M/s |
| **Two-fold reduction, 1024-step batch** | 8,689.218 s | 1,566,086,625,645 | **180.233 M/s** |

The proof-normalized operation rate rose **2.305%** on this one same-target comparison. The 1024-step wall time was longer because its randomized walk needed more operations before collision. Neither wall time estimates the next target's solve time. The later [combined four-product/1024-step solve](../cpu80-four-product-batch1024-2026-12-17/README.md) measured 186.614 M/s on the same signed target. ECDLP-96 has no signed CPU comparison for this change.

The [audited result](audited-result.json) binds the exact source commit, source archive, executable and raw evidence. The [proof](proof.json) passed both the current native verifier and [independent curve/ECDSA audit](../../../scripts/audit_cpu80_batch1024_2026_12_18.py). The candidate source commit was `808ea76d1cc17dc3182f3fb5f1f04006cdab2b58`, its executable SHA-256 was `8317883073934e37b71562201dae76da703b667b0b0ef65da301e885d12ce595`, and its source archive SHA-256 was `d4ddfb053617678b26748f937478cc18569d482f14f6e7667056094965b6f549`. The development executable reported `ecdlp 0.7.53`.

Repeat the audit with `python scripts/audit_cpu80_batch1024_2026_12_18.py --binary PATH_TO_TRUSTED_ECDLP`. Optional `--candidate-binary` and `--source` arguments additionally check the exact candidate executable and source ZIP against the pinned hashes. The auditor rejects changed artifact hashes, mismatched signed targets and invalid ECDSA proofs.
