# Char3-163 closed-form quadratic remainder, December 25–26 UTC

The Char3-163 `q27` degree-two fallback needs the remainder of the fixed
polynomial (Y^6+Y^3) modulo (Y^2+q_1Y+q_0). The candidate in
[`candidate.patch`](candidate.patch) computes that exact remainder from the
quadratic coefficients instead of allocating and dividing general
polynomials. An independent general-division comparison in
[`reference-test.cpp`](reference-test.cpp) passed **20,025** edge and seeded
random cases. The patch is archived for reproduction but **not adopted** into
the solver source.

The i9-14900K / RTX 4090 workstation then completed twelve 32-thread native
CPU solves across two original signed Char3-163 targets. Both arms reused the
same verified public factor base and generator log. The GPU continued its
separate ECDLP-96 public-table build. The control was an unmodified v0.7.101
build from the same local toolchain (SHA-256
`80a598daba731852b7af10b130f2126a423041e81f7c92a8ac941410c76676bc`);
the candidate SHA-256 was
`53bc6770dfecfbe32d374d9f74e3c3091241d15298c63bb2fa79d98a9e5d2c7c`.
Every proof verifies and matches the original accepted site target. These
retrospective proofs were **not resubmitted**.

| Original signed target | Control compute, three solves | Candidate compute, three solves | Median change |
| --- | --- | --- | ---: |
| [December 25, site proof #3961](https://ecdlp.live/proof/3961) | 18.959, **19.289**, 20.105 s | 19.224, **20.026**, 20.090 s | +3.8% |
| [December 26, site proof #4026](https://ecdlp.live/proof/4026) | 15.453, **15.744**, 16.260 s | 14.971, **15.536**, 15.877 s | −1.3% |

The December 26 order was control/candidate/candidate/control/control/candidate;
December 25 reversed it. The candidate won one day's median and lost the
other's, with no reliable end-to-end gain. The current released QPA path
therefore remains the workstation default. These are two target samples, not
a prediction of future solve time. Public factor-base construction is excluded.

[`raw-results-dec25.json`](raw-results-dec25.json) and
[`raw-results-dec26.json`](raw-results-dec26.json) are the exact workstation
harness outputs. The twelve signed proofs, both original signed beacons and
[`run.ps1`](run.ps1) are archived. The zero-context candidate patch applies
in a disposable worktree with `git apply --unidiff-zero candidate.patch`.
The [audit](audit.py) checks hashes, accepted site target identity, proof
compute fields, order, medians and native signatures:

```powershell
python docs/benchmarks/char3-h6-remainder-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The [original QPA contributor's MIT license and credit](../../../third_party/gevermann/README.md)
remain intact.
