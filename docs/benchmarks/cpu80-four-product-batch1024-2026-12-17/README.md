# ECDLP-80 CPU four-product multiplication with a 1024-step batch

The Windows 11 i9-14900K workstation completed a fresh 24-thread `word-seeded-negation` solve of the original signed December 17 ECDLP-80 target. The candidate combines four-product field multiplication with a 1024-step walk batch and heap-backed batch history. The RTX 4090 was concurrently searching BN-96. This repeat proof has the same target, public key and deterministic signature as both controls; it was not submitted again.

| Complete signed solve | Wall time | Operations | Operations per wall second |
| --- | ---: | ---: | ---: |
| [Four-product multiplication, 512 steps](../cpu80-four-product-2026-12-17/README.md) | 5,648.614 s | 1,023,359,892,597 | 181.170 M/s |
| [Two-fold reduction, 1024 steps](../cpu80-batch1024-2026-12-17/README.md) | 8,689.218 s | 1,566,086,625,645 | 180.233 M/s |
| **Four-product multiplication, 1024 steps** | **8,941.847 s** | **1,668,678,020,544** | **186.614 M/s** |

The candidate's proof-normalized operation rate rose **3.005%** against the four-product/512-step control and **3.540%** against the two-fold/1024-step control. It needed more operations before collision, so its wall time was longer than both controls. This is one same-target result, not a prediction of solve-time distributions or an ECDLP-96 CPU measurement.

The [audited result](audited-result.json) binds the exact source, executable and raw evidence. The [proof](proof.json) passed the native verifier and [independent curve/ECDSA audit](../../../scripts/audit_cpu80_four_product_batch1024_2026_12_19.py). The candidate source commit was `b298b6baf3ebbe2884fbfbee320abf8d84e65304`, its source archive SHA-256 was `15c6bf4bcf3726095ce8e3c890dc9d004f3552bfedead1d63e413d9bf10c0d66`, and its executable SHA-256 was `992b581406b7c24902d355fd049b5873642ffb6de38fe9ada64d32e8e3eaff42`. The executable reported `ecdlp 0.7.54`.

Repeat the audit with `python scripts/audit_cpu80_four_product_batch1024_2026_12_19.py --binary PATH_TO_TRUSTED_ECDLP`. Optional `--candidate-binary` and `--source` arguments also check the exact candidate artifacts. The auditor rejects changed hashes, mismatched signed targets and invalid proofs.
