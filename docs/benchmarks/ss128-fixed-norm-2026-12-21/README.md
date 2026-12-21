# SS-128 bounded-integer quartic norms on signed targets

The RTX 4090 workstation compared released v0.7.70 with a native CPU candidate
that evaluates the quartic norm using checked `i128` intermediates when they
fit, falling back to the original arbitrary-precision expression otherwise.
The only solver change between the binaries was this norm calculation. Two
original signed SS-128 targets were solved with each binary, reversing their
order on December 21. Each case used the same certified field logs, a fresh
generator-only forest, 16 workers restricted to logical CPUs 0–15, and a
concurrent ECDLP-96 CUDA solve. These historical proofs were not submitted
again.

| Signed target | Variant | Post-preload proof time | Target trials | Trials/s | Candidate-generation CPU ns/trial |
| --- | --- | ---: | ---: | ---: | ---: |
| December 20 | v0.7.70 | 13.959 s | 3,058,935 | 219,137 | 1,361 |
| December 20 | Bounded integer | 14.065 s | 3,139,527 | 223,216 | 1,015 |
| December 21 | v0.7.70 | 11.306 s | 2,495,634 | 220,735 | 1,341 |
| December 21 | Bounded integer | 11.186 s | 2,475,554 | 221,308 | 1,038 |

The candidate raised effective trial rate by **1.861%** and **0.260%** on the
two matched targets. Its candidate-generation phase, which includes norm
evaluation, used **25.422%** and **22.591%** less aggregate CPU time per trial.
Different worker schedules can find the same answer after different numbers
of trials, so the rate comparison is more informative than raw proof time.
Two targets support a modest gain, not an expected-time distribution. The
proof timer excludes certified field-log preparation and pre-beacon replay.

The [run script](run.ps1) pins both executable hashes, the signed inputs,
field-log database, and zero-node forest. Each case has its [proof and timing
record](2026-12-20-baseline/result.json), solver stdout/stderr, and SHA-256
digest. The [independent auditor](../../../scripts/audit_ss128_fixed_norm_2026_12_21.py)
binds each proof to the original signed target, checks the ECDSA signature and
curve answer, verifies telemetry and hashes, and invokes the native proof
verifier. Run it from the repository root with `--binary` pointing to any
current executable, or add `--require-matching-binary` when using the exact
candidate executable whose SHA-256 is recorded in [the manifest](manifest.json).
All 371 release tests, including exact norm comparisons through overflow and
fallback widths, and strict release Clippy checks passed.
