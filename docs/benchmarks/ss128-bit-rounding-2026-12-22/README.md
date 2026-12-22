# SS-128 bit-length rounding trial

The candidate uses bit lengths to avoid a full-width compare or shift in common exact LLL rounding cases. It is the [one-file patch](candidate.patch) against `ef1d18ae31b243e972cd3168d6668322645afc8a`; the tested candidate executable has SHA-256 `FDB7D8F48ED0134A057CD3BFFEF09C2B37BD7738AEB566A2E0FB3CA6EBEA1388`. The published v0.7.77 Windows CPU baseline has SHA-256 `D48F80797269CDEA66FD65F7DD0D5C3D29C62F3C29198120E9237C4FDFCDED95`.

Both binaries completed each original signed target on the i9-14900K RTX 4090 workstation with 16 P-core logical workers (`0x0000ffff`) while ECDLP-96 used the GPU. Each case copied the same generator-only forest (SHA-256 `4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f`) and reused the same certified SS-128 field logs. The [first runner](run.ps1) used baseline/candidate order on December 20 and candidate/baseline on December 21; the [additional runner](run-extra.ps1) used those orders on December 18 and 22. Preloading and the earlier field-log construction are excluded from the proof timer.

| Signed UTC target | Baseline trials/s | Candidate trials/s | Change | Candidate basis time per trial |
| --- | ---: | ---: | ---: | ---: |
| December 18 | 186,993 | 198,421 | +6.11% | 41,872 ns |
| December 20 | 236,048 | 239,510 | +1.47% | 43,755 ns |
| December 21 | 238,066 | 237,342 | −0.30% | 44,247 ns |
| December 22 | 239,290 | 239,333 | +0.02% | 44,045 ns |

December 18 collided after only about 85,000 trials and 0.45 seconds, so its rate is startup-sensitive. The three longer comparisons are mixed; the candidate's basis time per trial also improves on December 20 but worsens on December 21 and 22. **Keep the released rounding path.** This change does not demonstrate a reliable gain. Collision lengths differ across binaries, so their individual proof times do not rank expected solve time.

Each dated `baseline` and `candidate` directory contains the complete signed [proof](2026-12-22/candidate/proof.json), [result](2026-12-22/candidate/result.json) with pinned proof hash, and native [phase log](2026-12-22/candidate/solve.stderr.log). All eight proofs passed the published v0.7.77 `ecdlp verify` command and the independent `python scripts/audit_ecdsa.py PROOF` check after transfer; the exact lattice tests, including the independent rational rounding oracle and all-width reduced-basis checks, passed on the candidate. None of these retrospective proofs was resubmitted.
