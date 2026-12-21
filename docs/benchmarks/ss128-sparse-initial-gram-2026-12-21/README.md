# SS-128 sparse initial Gram matrix, December 21, 2026

**Decision: adopt the exact sparse construction.** Each quartic target shift begins with a rank-four modular-kernel basis: row zero has only the modulus on one pivot axis; the other three rows have a signed pivot coefficient and one distinct unit coordinate. Its integer Gram matrix therefore needs ten pivot products and three diagonal increments. The candidate constructs it directly before the unchanged exact LLL reducer. Tests compare it with all sixteen general dot products for every pivot position and replay the exact LLL state across supported supersingular widths.

Four complete solves of two **original signed** SS-128 targets on the Windows 11 i9-14900K / RTX 4090 workstation compare released v0.7.73 with the candidate. Both used 16 workers pinned to logical CPUs 0–15, the same certified field logs, and separate fresh copies of the generator-only forest. The run order was reversed on the second target. The ECDLP-96 GPU solve was active at the start of each case.

| Signed target | Variant | Post-preload proof time | Target trials | Trials/s | Lattice-basis CPU ns/trial |
| --- | --- | ---: | ---: | ---: | ---: |
| December 20 | v0.7.73 control | 13.254 s | 3,088,967 | 233,059 | 45,097 |
| December 20 | Sparse Gram candidate | 13.088 s | 3,082,807 | 235,545 | 44,698 |
| December 21 | Sparse Gram candidate | 10.546 s | 2,469,602 | 234,174 | 44,850 |
| December 21 | v0.7.73 control | 10.750 s | 2,494,850 | 232,079 | 45,423 |

Target-trial throughput rose **1.066%** and **0.903%**. Aggregate lattice-basis CPU time per trial fell **0.886%** and **1.262%**. These are modest gains from two retrospective targets, not a prediction of the next random collision. The timer starts after certified field-log replay; it excludes the earlier field-log campaign and each run's preload. None of these historical proofs was resubmitted.

The [runner](run.ps1) pins the released control SHA-256 `0aa75b76f7115bfc1b870f04d34dc2411780571c4646fe96ea93f1c8afe7ec40` and candidate SHA-256 `f7d10ff105f028674b72ed5264edbb6b2204c0f501d59ecaef03199d88354972`. The [manifest](manifest.json) records the runner, [exact source patch](candidate.patch), source commit and certified input hashes. Each case retains its [proof and result](2026-12-20/baseline/result.json) with raw phase logs; matching target and signature fields are checked against the earlier archived signed originals. Run `python scripts/audit_ss128_sparse_initial_gram_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root to repeat the independent ECDSA, target, telemetry, hash and native proof audits. All four passed with the exact candidate binary; all 371 release tests, strict Clippy and formatting passed.
