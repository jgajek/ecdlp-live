# SS-128 quartic cofactor phase profile

The first profiled v0.7.57 signed December 19, 2026 SS-128 solve took
11.198 seconds after the certified logs were preloaded. It completed
1,456,931 candidate trials in 91,074 16-norm cofactor batches. The
aggregated CPU time within the cofactor phase was 59.505 seconds:

| Operation | Aggregated CPU time | Share of cofactor time |
| --- | ---: | ---: |
| Combined-norm GCD | 27.990 s | 47.0% |
| Factor-base product modulo combined norm | 19.855 s | 33.4% |
| Per-norm cofactor stripping | 11.322 s | 19.0% |
| Multiplication of combined norms | 0.312 s | 0.5% |

The [signed proof](proof.json) passed the native verifier and independent
ECDSA audit. Its SHA-256 is
`38ecfee7091591c16af61180e69ee3b65e21508adecc13f782e4b2b42c48678f`.
The [stdout](stdout.log) and [stderr](stderr.log) contain the full run and
phase metrics. The diagnostic executable SHA-256 was
`f462170e2997e1fe405dad2045b06ce0d77548cad86570bb913689e665364694`.
The [run script](run-profile.ps1) records the signed input and checks the
binary hash, certified forest manifest, generator cache, and beacon round.

The time counters accumulate across 16 workers, so they exceed elapsed wall
time. This profile located the dominant batch operation and motivated the
[binary GCD same-target comparison](../ss128-binary-gcd-2026-12-19/README.md).
