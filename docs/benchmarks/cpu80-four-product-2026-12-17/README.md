# ECDLP-80 CPU four-product field multiplication

The Windows 11 i9-14900K workstation completed a fresh 24-thread `word-seeded-negation` solve of the original signed December 17 ECDLP-80 target. This candidate keeps the released two-fold reduction and 512-step walk batch, but computes the field-multiplication cross term from two independent half-width products instead of Karatsuba's dependent sum and subtraction. Its target, handle and deterministic signature match the released 512-step control. The RTX 4090 searched BN-96, then ECDLP-96, during this CPU run. The repeat proof was saved without submitting the same handle and target again.

| Complete signed solve | Wall time | Operations | Operations per wall second |
| --- | ---: | ---: | ---: |
| [Released two-fold/512-step control](../cpu80-twofold-batch512-2026-12-18/README.md) | 6,215.013 s | 1,094,918,753,548 | 176.173 M/s |
| **Four-product multiplication, 512 steps** | 5,648.614 s | 1,023,359,892,597 | **181.170 M/s** |

The proof-normalized operation rate rose **2.836%** on this one same-target comparison. The four-product wall time was shorter, but its randomized walk also collided after fewer operations. This does not predict the next target's solve time. A separate [1024-step batch candidate](../cpu80-batch1024-2026-12-17/README.md) measured 180.233 M/s on the same target, 0.520% below this four-product candidate. The later [combined four-product/1024-step solve](../cpu80-four-product-batch1024-2026-12-17/README.md) measured 186.614 M/s. ECDLP-96 still lacks a signed CPU comparison for either change.

The [audited result](audited-result.json) binds the exact source commit, source archive, executable and raw evidence. The [proof](proof.json) passed the current native verifier and [independent curve/ECDSA audit](../../../scripts/audit_cpu80_four_product_2026_12_18.py). The candidate source commit was `011eb4510c5c91119ebba76297c8a899c8a06db3`, its executable SHA-256 was `88ecf6da1117f5af460e0b7d8adb9c045c8d139a9adf2eface5f1aae1abf5d56`, and its source archive SHA-256 was `fc722685e6831bd3ac60c79f3e06ff637d49ecb7989b7d73bac86d2d5b057130`. The development executable reported `ecdlp 0.7.53`.

Repeat the audit with `python scripts/audit_cpu80_four_product_2026_12_18.py --binary PATH_TO_TRUSTED_ECDLP`. Optional `--candidate-binary` and `--source` arguments additionally check the exact candidate executable and source ZIP against the pinned hashes. The auditor rejects changed artifact hashes, mismatched signed targets and invalid ECDSA proofs.
