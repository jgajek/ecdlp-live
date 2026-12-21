# SS-128 exact Gram-suffix update, December 21, 2026

**Decision: adopt the exact suffix update.** After adjacent LLL rows swap, the rows before the swap still span the same prefix. Their Gram-Schmidt determinants stay exact, and the two swapped rows' earlier projection numerators only exchange places. The candidate recomputes the suffix beginning at the first swapped row instead of all four columns. A first implementation swapped entire cached rows and failed the existing exact-replay tests; it was corrected before any solve. The archived [patch](candidate.patch) is the tested version.

| Original signed target | Variant | Trials | Timed proof compute | Trials/s | Basis aggregate µs/trial |
| --- | --- | ---: | ---: | ---: | ---: |
| December 20 | Released v0.7.69 control | 3,132,647 | 14.855 s | 210,882 | 52.052 |
| December 20 | Exact suffix candidate | 3,082,759 | 14.053 s | 219,367 | 48.365 |
| December 21 | Exact suffix candidate | 2,498,418 | 11.419 s | 218,795 | 48.518 |
| December 21 | Released v0.7.69 control | 2,492,418 | 11.728 s | 212,519 | 51.315 |

Effective trial rate rose **4.024%** and **2.953%** in the two same-target pairs. Basis cost per trial fell **7.083%** and **5.451%**. Trial counts differ because workers race to the first complete certified lift; trials/s is the throughput measure. The complete proof timer starts after certified field-log replay, so it excludes the earlier logarithm campaign and pre-beacon setup. All four cases used 16 CPU workers pinned to logical CPUs 0–15 on the i9-14900K RTX 4090 workstation. The ECDLP-96 GPU solve was active when each case started. Run order was reversed across dates to reduce order bias. This small sample does not establish an expected wall-time distribution.

Each case used the same certified logs and a fresh copy of the same generator-only forest; it did not reuse target-specific progress. The [runner](run.ps1) pins the exact binary hashes, forest hash, live daily completion and original signed beacons, and writes one result manifest per proof. The control binary SHA-256 was `8733e68449a4efabb0a2cec91304d204f62ca97de7b12e4841ed508c6394c304`; the candidate SHA-256 was `0ed5801183c38a6f2c7fba45a6088dd48b8ec8fc070ea975fe514e9910773821`. The candidate is the v0.7.69 source plus the archived patch; main's intervening commit changed only documentation.

The [independent auditor](../../../scripts/audit_ss128_gram_suffix_2026_12_21.py) checks all four original signed proofs, ECDSA signatures, target identity against the previously archived December 20 and 21 proofs, exact binary and certified-input hashes in the manifests, phase telemetry, and native verification. Run `python scripts/audit_ss128_gram_suffix_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root. All four passed using the exact candidate binary. The exact lattice-replay and all-width kernel tests passed, as did the full 371-test release suite, `cargo fmt --check`, and strict release Clippy. No historical benchmark proof was resubmitted to the site.
