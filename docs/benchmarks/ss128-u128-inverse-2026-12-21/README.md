# SS-128 fixed-width quartic inversion, December 21, 2026

**Decision: adopt the fixed-width inverse for quartic lifts when the modulus fits 128 bits.** The candidate replaces one arbitrary-precision modular inverse per lattice basis with a bounded binary inverse on `u128`; wider moduli retain the arbitrary-precision path. On two original signed SS-128 targets, four complete solves in reversed order measured +0.973% and +1.961% effective target-trial throughput.

| Signed UTC target | Variant | Trials | Proof compute time | Trials/s | Basis aggregate µs/trial |
| --- | --- | ---: | ---: | ---: | ---: |
| December 20 | Baseline | 3,088,391 | 14.860 s | 207,833 | 53.335 |
| December 20 | Fixed-width inverse | 3,129,767 | 14.914 s | 209,854 | 52.358 |
| December 21 | Fixed-width inverse | 2,500,242 | 11.867 s | 210,689 | 52.124 |
| December 21 | Baseline | 2,483,346 | 12.018 s | 206,636 | 53.633 |

Each case used the **same exact executable** (SHA-256 `6864728ba74d5d772840112fc3d5d603d3ddaa465474d559f57a2abee63d99cc`) with an environment switch selecting the two inverse implementations. Sixteen CPU workers were pinned to logical CPUs 0–15 on the Windows 11 i9-14900K / RTX 4090 workstation. A fresh copy of the same generator-only forest and the same certified field logs were used for every solve. BN-96 CUDA ran concurrently and remained near 3.14 billion operations/s. The proof timer begins after certified log replay, so it does not include the substantial process startup and replay time. Random collision lengths differ; trials/s and basis cost per trial are the comparison measures. The original daily proofs had already been submitted, so these benchmark proofs were saved without duplicate submission.

The [runner](run.ps1), [four proofs and telemetry manifests](.), and original daily proofs are archived. The runner checks the executable and generator-forest hashes, certified logs, signed beacons and daily SS-128 submission status before solving. The candidate implementation is commit `d165902` (cherry-picked onto main as `926f927`); the production default is fast for at most 128-bit moduli, with `ECDLP_QUARTIC_U128_INVERSE=0` available for an explicit fallback.

Run `python scripts/audit_ss128_u128_inverse_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root. The auditor verifies every proof with independent Python curve/ECDSA arithmetic and the native verifier, confirms each signed target matches its original daily proof, and checks proof hashes, certified-log identity, trial counts and phase telemetry. All four passed against the exact candidate executable. The result supports a small throughput improvement on these two targets; it does not establish a universal gain on other curves or machines.
