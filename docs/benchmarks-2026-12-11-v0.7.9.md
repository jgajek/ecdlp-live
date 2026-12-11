# December 11 UTC v0.7.9 packaged CPU actual daily solves

The published [Windows CPU v0.7.9 archive](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.9) solved all five small original daily targets on an Intel Core Ultra 7 155H laptop. Its downloaded SHA-256 was `f66248f9d83716a9c606f713cac01cfe6d3872e6301c5c2ce89988a8a7d1ed47`, matching the release's `SHA256SUMS`. `SOURCE.txt` identifies merged commit `f27f4f44e723b526abc22f56ebd5f990d850f5a7`. Each case used a new process and empty working directory, 22 CPU workers, and the signed December 11 beacon. Full wall time includes setup, search, signing and proof output. Every proof passed the native verifier and independent Python curve, subgroup and ECDSA checks. Nothing was submitted.

This is one randomized target per curve and method. The [running benchmark record](benchmarks.md) contains the matched three-day CPU comparison; these single runs do not establish a method or version speedup. The [same-day RTX 4090 record](benchmarks-2026-12-11-v0.7.9-cuda.md) is a separate machine and GPU backend.

<!-- actual-solves:start -->

Snapshot: **2026-12-11**, `ecdlp 0.7.9`, **Intel(R) Core(TM) Ultra 7 155H**, 22 CPU workers.

Actual project dates: 2026-12-11; 1 fresh run per date/method. Budget 180 s plus 10 s process grace. No submissions.

Client SHA-256: `52ff3ba640f0b0d82ccc0b2d19a4498a640f60fb69f4b14269797c8187a57c58`. [Raw measurements and signed proof paths](benchmarks/cpu-2026-12-11-v0.7.9-release/results.json).

Conditions: Published v0.7.9 Windows CPU archive; isolated laptop CPU; 22 worker threads; signed December 11 UTC daily targets; one fresh run per curve; full solve wall clock through proof output; no simultaneous local compute job.

| Curve | Measured method | Time | Comparison coverage |
|---|---|---:|---|
| `ecdlp-36` | `auto` | 0.056 s | Single method measured |
| `ecdlp-52` | `auto` | 0.498 s | Single method measured |
| `ecdlp-64` | `auto` | 8.943 s | Single method measured |
| `ss-36` | `auto` | 0.046 s | Single method measured |
| `ss-52` | `auto` | 0.166 s | Single method measured |

Only one method was measured, so this snapshot establishes no method ranking.

| Curve | Method | Verified actual solves | Median complete wall time |
|---|---|---:|---:|
| `ecdlp-36` | `auto` | 1/1 | 0.056 s |
| `ecdlp-52` | `auto` | 1/1 | 0.498 s |
| `ecdlp-64` | `auto` | 1/1 | 8.943 s |
| `ss-36` | `auto` | 1/1 | 0.046 s |
| `ss-52` | `auto` | 1/1 | 0.166 s |

Medians require every scheduled challenge for that method to finish and verify. An unfinished run contributes no solve time. These are observed results on the listed rounds, not a guaranteed winner on another daily target.

<!-- actual-solves:end -->
