# SS-128 symmetric Gram construction, December 21, 2026

**Decision: keep the released Gram construction.** Computing only the ten distinct entries of a symmetric 4×4 integer Gram matrix instead of all sixteen was mathematically equivalent, but did not improve complete signed-solve throughput on the RTX 4090 workstation's CPU. The candidate was +0.131% on one target and −0.607% on the other, well within run variation. Gram-basis cost per trial moved −0.367% and +0.772%, respectively.

| Signed UTC target | Variant | Trials | Proof compute time | Trials/s | Gram-basis aggregate µs/trial |
| --- | --- | ---: | ---: | ---: | ---: |
| December 20 | Released baseline | 3,111,991 | 14.950 s | 208,160 | 52.620 |
| December 20 | Symmetric candidate | 3,092,711 | 14.838 s | 208,432 | 52.427 |
| December 21 | Symmetric candidate | 2,521,762 | 12.127 s | 207,946 | 52.560 |
| December 21 | Released baseline | 2,514,978 | 12.021 s | 209,215 | 52.157 |

These are four independent full solves of the original signed daily targets, with candidate and baseline run in reverse order on the second date. Each used the same exact release-based candidate binary, 16 workers pinned to logical CPUs 0–15, the same certified field logs, and a fresh copy of the same generator-only forest. `compute_ms` begins after certified log replay; full process startup and replay took substantially longer and are not represented in the proof timer. BN-96 CUDA was running during the comparison; three case manifests record its presence at launch. The first baseline manifest was reconstructed after a benchmark-wrapper exit-code error, so its BN co-residency field is unknown. Its original proof and solver logs were preserved and independently reverified. No benchmark proof was submitted because the original daily proofs had already been submitted.

The [candidate patch](candidate.patch) and [runner](run.ps1) reproduce the trial. The candidate was built in release mode from v0.7.68 plus the patch (SHA-256 `1abf9b4f5edfdaaa2201a85182f753af9425cf5b203ccfd5908aaa75ea90f1e1`). The runner checks the binary, generator forest, generator result, certified logs, live daily status, and signed beacons before solving. The [four result manifests and proof/log files](.) include the binary and proof hashes, trial counts, and phase telemetry. The original daily proofs for both dates are included so the signed target can be compared byte for byte at the proof-field level.

Run `python scripts/audit_ss128_symmetric_gram_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root. The auditor checks every proof against the independently implemented Python ECDSA verifier, rechecks it with the native verifier, compares its signed target with the original daily proof, and checks hashes and telemetry against the manifests. All four passed using the exact candidate binary. The candidate therefore remains an archived experiment, not a solver default or a new release feature.
