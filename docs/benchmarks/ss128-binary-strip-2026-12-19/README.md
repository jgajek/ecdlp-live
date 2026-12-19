# SS-128 per-norm binary GCD, signed-target comparison

The quartic smooth-lift search first finds which factor-base primes divide a
batch of 16 candidate norms. It then strips powers of those primes from each
norm. The v0.7.58 implementation used division-based Euclidean GCD for that
second step. This experiment uses the existing binary shift/subtract GCD for
both per-norm GCDs, leaving the accepted smoothness criterion unchanged.

| Same signed December 19 SS-128 target | Official v0.7.58 | Binary-strip candidate |
| --- | ---: | ---: |
| Complete post-preload target solve | 9.656 s | 9.296 s |
| Quartic candidate trials | 1,437,059 | 1,453,491 |
| Trials / target-search second | 148,825 | 156,357 (+5.06%) |
| Aggregated per-norm stripping CPU time | 11.337 s | 5.852 s (-48.38%) |
| Aggregated large-product reduction CPU time | 19.525 s | 20.860 s |
| Fresh-process wall time, including certified log replay | 125.700 s | 125.039 s |

Both were complete solves of the same signed target on the RTX 4090
workstation's i9-14900K, with 16 workers pinned to logical CPUs
`0x0000ffff`. Both used beacon round `34945012`, the same certified field
logs (`59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`),
and a fresh copy of the generator-only descent forest. The [control
proof](baseline/proof.json), [control stdout](baseline/stdout.log), and
[control stderr](baseline/stderr.log) are archived alongside the [candidate
proof](candidate/proof.json), [candidate stdout](candidate/stdout.log), and
[candidate stderr](candidate/stderr.log). The proof hashes are
`28fa8f312aff452c9019bb631882a73ea5b7228ebeeae12b02570ea8b3c5b672` and
`eb399198aff4d55f6585665d306181d775aebf5023b519d31c2172d602a3b7f2`.

The control used the official Windows CPU v0.7.58 executable (SHA-256
`b7232e5f1efd790a2e2588b517cf744bdf1028aba892f05d172ed8e0422cd279`).
The candidate executable SHA-256 was
`4e5d3bb29ac86b72e9a5dda664c04c264bac3f2356a27b245061d7e69ef1fe38`.
The [hash-pinned run script](../ss128-binary-gcd-2026-12-19/run-profile.ps1)
preflights the signed inputs and refuses to overwrite a run directory.
The [archive audit](../../../scripts/audit_ss128_binary_strip_2026_12_19.py)
checks both hashes, identical signed target and solution, telemetry, and
native plus independent ECDSA proof verification. A focused unit test
compares batched cofactors with independent trial division.

This one-target pair supports the narrower conclusion that per-norm binary
GCD improved this complete solve. It does not estimate the distribution of
future solve times. Certified field-log construction is excluded; the
fresh-process wall figures include replay of the already-built logs.
