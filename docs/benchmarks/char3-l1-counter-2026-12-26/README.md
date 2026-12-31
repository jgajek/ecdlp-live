# Char3-163 Layer 1 trial-counter experiment, December 26 UTC

The i9-14900K / RTX 4090 workstation completed **twelve native CPU solves**
of the same original signed Char3-163 target as accepted [site proof #4026](https://ecdlp.live/proof/4026).
The GPU continued the separate ECDLP-96 public-table build. Each 32-thread
process reused the same verified public factor base and generator-log cache.
These retrospective proofs were verified and **not resubmitted**.

The candidate in [`candidate.patch`](candidate.patch) replaces the contended
per-trial atomic diagnostic counter in Gunnar Evermann's credited Layer 1
search with a worker-local counter and one final atomic addition. It does not
change field arithmetic or the proof pipeline. The patch is preserved for
reproduction, but **is not adopted** into the solver source.

| Comparison | Baseline compute, three complete solves | Candidate compute, three complete solves | Median change |
| --- | --- | --- | ---: |
| Published v0.7.94 versus patched v0.7.101 | 13.601, **13.981**, 14.061 s | 14.635, **14.670**, 16.121 s | +4.9% |
| Unmodified v0.7.101 versus patched v0.7.101, same local toolchain | 14.574, **15.824**, 15.828 s | 15.414, **15.967**, 15.981 s | +0.9% |

Both cohorts ran baseline/candidate/candidate/baseline/baseline/candidate.
The first compares against the exact published v0.7.94 executable (SHA-256
`27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343`).
The second isolates the source change: both binaries use v0.7.101 source and
the same Windows Clang/Rust toolchain. Its unmodified control SHA-256 is
`80a598daba731852b7af10b130f2126a423041e81f7c92a8ac941410c76676bc`;
the candidate is
`b95ebe1084bd567dd6027d28a0e459c3625f5c694636aa579022ae9ad05cc8a2`.
Public preloading ran in each process; public factor-base construction is
excluded. The small same-target samples do not establish a future solve-time
distribution, but they give no evidence to displace the current 32-thread
solver.

[`raw-results-release.json`](raw-results-release.json) and
[`raw-results-same-build.json`](raw-results-same-build.json) are the exact
workstation harness outputs. The twelve archived proof files, signed beacon,
and [`run.ps1`](run.ps1) permit replay and verification. The zero-context
candidate patch applies with `git apply --unidiff-zero candidate.patch`.
The proof signature,
public key, message, and beacon in every trial match the accepted site proof.
To check hashes, target identity, compute times, medians, and each native proof:

```powershell
python docs/benchmarks/char3-l1-counter-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The [original QPA contributor's MIT license and credit](../../../third_party/gevermann/README.md)
remain intact.
