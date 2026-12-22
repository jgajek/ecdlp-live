# SS-128 LLL stop-check comparison

The candidate checks the cancellation flag and deadline once per exact rank-four LLL iteration, instead of again before each of its at most three row reductions. This removes repeated clock reads from the descent hot path. The one-file [patch](candidate.patch) was built from `6fe13d5832ea243bd9f03918648ecb46e79adea3`; its Windows CPU executable SHA-256 is `CA6B22F3AAB8C988220A0D1CAC8447B0715BEE9B87917BC7F4CD6CC30D895489`. The published v0.7.77 control SHA-256 is `D48F80797269CDEA66FD65F7DD0D5C3D29C62F3C29198120E9237C4FDFCDED95`.

Each binary completed each original signed target on the i9-14900K/RTX 4090 workstation. The [first runner](run.ps1) tested baseline then candidate on December 20 and reversed the order on December 21; the [additional runner](run-extra.ps1) tested December 22. All six processes used 16 P-core logical workers (`0x0000ffff`), identical certified SS-128 field logs, and a fresh copy of the same generator-only forest (SHA-256 `4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f`). ECDLP-96 was running on the GPU. The proof timer excludes field-log construction and preload replay.

| Signed UTC target | Baseline trials/s | Candidate trials/s | Change | Baseline basis ns/trial | Candidate basis ns/trial |
| --- | ---: | ---: | ---: | ---: | ---: |
| December 20 | 236,994 | 242,323 | +2.25% | 44,108 | 43,041 |
| December 21 | 237,611 | 238,132 | +0.22% | 44,091 | 43,998 |
| December 22 | 238,569 | 242,990 | +1.85% | 44,059 | 43,035 |

The candidate improves effective target-trial rate and measured basis work on all three pairs, so it is adopted. This is a small improvement measured on retrospective targets, not an estimate of future solve-time distribution. Different thread interleavings require different numbers of trials to reach a collision, so the individual proof timers are not direct rankings. These historical proofs were not resubmitted.

Each dated `baseline` and `candidate` directory contains a full signed [proof](2026-12-22/candidate/proof.json), [result](2026-12-22/candidate/result.json) with pinned hashes and phase counters, and raw logs. Within each pair, beacon, public key, message and signature match. All six proof hashes matched their result files, passed native `ecdlp verify`, and passed the independent `python scripts/audit_ecdsa.py PROOF` check. The candidate's release-mode exact lattice tests passed, including the rational rounding oracle, all-width reduced-basis checks and stop-input behavior.
