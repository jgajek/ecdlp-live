# SS-128 exact lattice rounding with quotient and remainder

**Decision: adopt the exact quotient-and-remainder rounding path.** In rank-four lattice size reduction, a coefficient outside the common `(-1, 1)` fast path requires an integer quotient and remainder to round it to the nearest integer. Released v0.7.72 divided, then multiplied the quotient back and subtracted to form the remainder. The candidate uses `BigInt::div_rem` once. It keeps the same strict half-way comparison, sign rule, arbitrary-precision range and exact LLL invariants.

Four complete original signed SS-128 solves on the i9-14900K RTX 4090 workstation compared the released executable with the candidate. Both used 16 workers on logical CPUs 0–15, the same certified field logs, separate fresh copies of the same generator-only forest, and the same signed target per pair. Run order was reversed on the second date. ECDLP-96 continued on the GPU during all four runs. The earlier field-log campaign and each run's certified-log preload are outside the proof timer. Historical proofs were verified but not resubmitted.

| Signed target | Variant | Post-preload proof time | Target trials | Trials/s | Lattice-basis CPU ns/trial |
| --- | --- | ---: | ---: | ---: | ---: |
| December 20 | v0.7.72 | 13.442 s | 3,082,759 | 229,338 | 46,228 |
| December 20 | `div_rem` candidate | 13.342 s | 3,132,231 | 234,765 | 45,258 |
| December 21 | v0.7.72 | 10.821 s | 2,502,386 | 231,253 | 45,687 |
| December 21 | `div_rem` candidate | 10.544 s | 2,474,162 | 234,651 | 45,252 |

Post-preload target-trial throughput increased **2.366%** and **1.470%** on the two targets. Aggregate lattice-basis cost per trial fell **2.099%** and **0.951%**. Parallel worker schedules can find a valid answer after different trial counts; the rate and phase counters are more useful than comparing raw proof times alone. Two targets on one CPU do not establish a universal expected speedup.

The [exact runner](run.ps1) pinned released v0.7.72 SHA-256 `f40d472ffefeae99cdc93be2fad5075b8503b8ad640c308cf3774d99040d3911` and candidate SHA-256 `c5dc90bdd797dd0cb104b68b225ba0eb97f5634ea28e14b17364f5275ed1ad0e`, then checked certified inputs and original signed beacons before each solve. Its hash is recorded in [the manifest](manifest.json). Each case retains its signed proof, exact result hashes and phase telemetry, plus solver logs. The [independent auditor](../../../scripts/audit_ss128_round_divrem_2026_12_21.py) checks every proof against the original signed target, independently verifies its ECDSA signature, binds exact inputs and telemetry, and runs the native verifier. Run `python scripts/audit_ss128_round_divrem_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root. All 371 release tests, strict release Clippy and formatting passed.
