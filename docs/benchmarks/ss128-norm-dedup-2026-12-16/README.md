# SS-128 borrowed and deduplicated candidate norms

This comparison solves two original, signed SS-128 daily targets on the Windows 11 i9-14900K / RTX 4090 workstation. The v0.7.44 Windows CPU release is the baseline (executable SHA-256 `16aee91268523b4dd137392d113a1e54bf764c155a4ff36abdfbfa0b7331c33e`). The candidate is built from this branch (SHA-256 `7081185c50996da480f99a53dbdbedc6433db8adcefcdb9098ca7ad081ce7e21`). It passes candidate norms to the batched smoothness screen by reference and omits repeated equal norms from their shared product. Every norm still receives its own cofactor and the original exact candidate checks.

Each variant ran in a fresh process with 16 CPU threads, the same certified field logs, a fresh **generator-only** forest, and the same signed target and round-derived search seed. The baseline ran first. BN-96 CUDA orbit search shared the workstation; its throughput fell while these CPU solves ran. Complete wall time includes certified-log replay, beacon verification, target search, and proof creation; the driver's subsequent native proof verification is outside that clock. Earlier relation collection and field-log construction, network submission, and the concurrent GPU work are excluded. The same-target proof and deterministic signature had already been submitted, so these retrospective repeats were not resubmitted.

| Signed target | Baseline wall | Candidate wall | Baseline trials / compute s | Candidate trials / compute s | Rate difference |
| --- | ---: | ---: | ---: | ---: | ---: |
| [December 14](dec14/results.json) | 208.375 s | 204.314 s | 3,284.2 | 3,300.6 | +0.50% |
| [December 15](dec15/results.json) | 438.195 s | 437.125 s | 3,410.2 | 3,413.5 | +0.10% |

The candidate processed 145,223 versus 145,191 trials on December 14 and 935,120 versus 935,264 on December 15. These different parallel trial counts and small throughput margins do **not** establish a dependable future latency improvement. All four complete proofs passed the native verifier and an independent Python curve/ECDSA audit. The [byte-hash manifest](manifest.json) covers the exact benchmark scripts, result records, proofs, and stdout/stderr logs in this archive. The trial rate divides the target trial count by the proof's post-preload `compute_ms`, so it excludes the certified-log replay included in wall time.
