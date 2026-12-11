# RTX 4090 workstation: CPU thread sweep on actual daily curves

The Windows 11 x64 workstation has an Intel Core i9-14900K (32 logical CPUs) and an RTX 4090. This record measures its **CPU**, using the `auto` backend in the exact published v0.7.9 Windows CUDA executable. The GPU was present but was not used by these solves. The packaged executable SHA-256 is `fb5ecf4495ea6f6812cad0be8aa98e488ad49dc73160337bdab1965ca2718477`, and the downloaded CUDA archive SHA-256 is `87cae9719b371ed519220db689c402378d116daeb95099bc3cf92c959f3628cf`. Both match the [v0.7.9 release](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.9); `SOURCE.txt` identifies source commit `f27f4f44e723b526abc22f56ebd5f990d850f5a7`.

Every measurement is a **complete solve of an original, signed ecdlp.live daily target** from December 9, 10 or 11 UTC. Each curve/thread setting has one fresh process on each of the three days. The wall timer includes process startup, beacon verification, target derivation, search, signing and proof output. These 99 proofs passed both the native verifier and an independent Python curve, subgroup and ECDSA audit. They used test handles and were not submitted. [Every timing, proof hash and signed proof](benchmarks/cpu-workstation-2026-12-11-v0.7.9-release/results.json) is retained.

| Curve | 1 thread | 4 | 8 | 12 | 16 | 24 | 32 | Recommended |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `ecdlp-36` | 0.061 | 0.033 | 0.033 | 0.031 | 0.031 | 0.034 | 0.034 | `auto`, 4 CPU threads |
| `ecdlp-52` | 6.100 | 1.132 | 0.650 | 0.501 | **0.368** | 0.421 | 0.518 | `auto`, 16 CPU threads |
| `ecdlp-64` | — | — | 29.385 | **15.802** | 17.387 | 20.732 | 27.001 | `auto`, 12 CPU threads |
| `ss-36` | 0.049 | 0.033 | 0.033 | 0.033 | 0.032 | 0.033 | 0.036 | `auto`, 4 CPU threads |
| `ss-52` | 4.013 | 1.375 | 0.468 | **0.357** | 0.400 | 0.363 | 0.484 | `auto`, 12 CPU threads |

Times are median **complete wall seconds** over three daily targets. For 36-bit curves, differences of a few milliseconds are below a useful tuning margin; four workers leave more capacity free. The 12- versus 16-worker ECDLP-64 difference is modest compared with variation from search luck. These settings are the best current choices for **this workstation and build**, not universal thread counts. Runs were serial; CPU power, caches, thermals and background Windows activity were uncontrolled. The 8, 12, 16, 24 and 32 worker ECDLP-64 cases were all completed. The other four curves used 1, 4, 8, 12, 16, 24 and 32 workers.

The same machine's [CUDA record](benchmarks-2026-12-11-v0.7.9-cuda.md) contains an independently verified ECDLP-80 solve in 5 m 1 s at 32,768 GPU threads. CUDA startup makes the CPU preferable for the small curves in this sample; GPU is the current choice for ECDLP-80. No original ECDLP-96 or larger-curve proof was completed within the one-hour comparison budget, so none earns a solve-time claim here.

To audit and republish these scratch runs, use the exact tagged binary and `scripts/publish_workstation_cpu.py` with the three source directories, signed fixtures and expected executable hash. The publisher requires every one of the 99 cases and reruns both proof checks before producing the public record.
