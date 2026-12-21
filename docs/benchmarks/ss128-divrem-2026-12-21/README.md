# SS-128 exact Gram division on signed targets

**Decision: adopt the exact quotient-and-remainder update.** The fraction-free rank-four lattice reduction divides an integer Gram numerator by a leading determinant and must reject a nonzero remainder. The released v0.7.71 code computed a quotient and multiplied it back to check exactness. The candidate obtains quotient and remainder in one native `BigInt::div_rem` operation. The mathematical result, error check and arbitrary-precision range are unchanged.

Four complete original signed SS-128 solves on the i9-14900K RTX 4090 workstation compared the released executable with the candidate. Both used 16 workers on logical CPUs 0–15, the same certified field logs, separate fresh copies of the same generator-only forest, and the same signed target per pair. Run order was reversed on the second date. ECDLP-96 continued on the GPU during all four runs. The earlier field-log campaign and each run's certified-log preload are outside the proof timer. Historical proofs were verified but not resubmitted.

| Signed target | Variant | Post-preload proof time | Target trials | Trials/s | Lattice-basis CPU ns/trial |
| --- | --- | ---: | ---: | ---: | ---: |
| December 20 | v0.7.71 | 14.026 s | 3,126,263 | 222,891 | 48,297 |
| December 20 | `div_rem` candidate | 13.304 s | 3,118,359 | 234,393 | 45,438 |
| December 21 | v0.7.71 | 11.082 s | 2,476,482 | 223,469 | 48,143 |
| December 21 | `div_rem` candidate | 10.500 s | 2,478,626 | 236,060 | 44,950 |

Post-preload target-trial throughput increased **5.160%** and **5.634%** on the two targets. Aggregate lattice-basis cost per trial fell **5.921%** and **6.633%**. Parallel worker schedules can find a valid answer after different trial counts; the rate and phase counters are more useful than comparing raw proof times alone. Two targets on one CPU do not establish a universal expected speedup.

The [exact runner](run.ps1) pinned v0.7.71 SHA-256 `9672b863273c1bd8148ea3412b7aba1a3ccd0d6abdb12a8507f113393d90ce2d` and candidate SHA-256 `e660426a20c5587ca5501dec88fcb44609f0fbc03a279e4ecbce4b6b90f502cf`, then checked certified inputs and original signed beacons before each solve. Its hash is recorded in [the manifest](manifest.json). Each case retains the original signed proof, exact result hashes and phase telemetry, plus solver logs. The [independent auditor](../../../scripts/audit_ss128_divrem_2026_12_21.py) checks every proof against the original signed target, independently verifies its ECDSA signature, binds the exact inputs and telemetry, and runs the native verifier. Run `python scripts/audit_ss128_divrem_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root. All 371 release tests, including exact lattice replay at all supported SS widths, strict release Clippy and formatting passed.
