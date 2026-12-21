# SS-128 squared missing-prime descent, December 21, 2026

**Decision: keep the released quartic descent.** A squared cofactor `q²` can describe one missing quartic ideal with valuation two. The candidate retains that exact equation instead of rejecting the cofactor, and the focused `17²` test verifies its coefficient and reconstructed field logarithm. But neither candidate build improved complete signed-solve throughput on the RTX 4090 workstation's CPU. The optimized screen was 0.388% and 0.859% slower than its baseline on the two tested targets. The feature remains an archived experiment rather than a solver default.

| Build | Signed UTC target | Setting | Trials | Proof compute time | Trials/s | Basis µs/trial |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Initial | December 20 | Released behavior | 3,123,319 | 14.729 s | 212,052 | 51.807 |
| Initial | December 20 | Squared-prime | 3,184,711 | 15.068 s | 211,356 | 52.173 |
| Initial | December 21 | Squared-prime | 2,481,954 | 11.753 s | 211,176 | 51.994 |
| Initial | December 21 | Released behavior | 2,530,978 | 11.928 s | 212,188 | 51.700 |
| Optimized screen | December 20 | Released behavior | 3,044,967 | 14.254 s | 213,622 | 51.277 |
| Optimized screen | December 20 | Squared-prime | 3,110,615 | 14.618 s | 212,793 | 51.656 |
| Optimized screen | December 21 | Squared-prime | 2,503,762 | 11.759 s | 212,923 | 51.420 |
| Optimized screen | December 21 | Released behavior | 2,480,578 | 11.550 s | 214,769 | 50.784 |

Each row is a complete original signed daily solve. Each pair used one exact binary with `ECDLP_QUARTIC_PRIME_POWER=0` or `1`, 16 CPU workers pinned to logical CPUs 0–15, the same certified field logs, and a fresh generator-only forest. Candidate order was reversed on December 21. BN-96 CUDA was active during all eight solves. `compute_ms` excludes certified-log replay and startup; the proof timer covers target derivation, search, signing, and output. The signed December 20 and 21 targets had already been submitted, so these benchmark proofs were not resubmitted.

The [initial patch](initial-candidate.patch) and [optimized-screen patch](optimized-candidate.patch) apply to v0.7.69. The optimized screen cheaply rejects impossible squares before its integer square root and feature-flag check. Release-mode quartic tests passed for both source states. Exact Windows binaries had SHA-256 `ca0b6a0a65e77bdeb26a8a61921ec910a484099f6a68f26d10784546d2100e40` and `6f83632a66d15b9eeaed541b0b483b29692a702b951702c776be5c2530c153af`, respectively. The [initial](initial/run.ps1) and [optimized](optimized/run.ps1) runners guard the binary, forest, certified logs, daily status, and signed beacons before solving.

The eight proof files, result manifests, solver logs, and both original daily proofs are archived here. Run `python scripts/audit_ss128_prime_power_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root. The auditor checks proof digests and telemetry, compares signed target fields with the original daily proofs, independently verifies every signature and curve relation, and invokes the native verifier. All eight passed. This evidence establishes correctness of the accepted relation shape and the measured throughput cost; it does not establish a practical increase in completed-solve success probability.
