# December 10 UTC v0.7.3 actual daily CPU solves

These are five fresh solves of original ecdlp.live daily targets on the Intel Core Ultra 7 155H laptop. The v0.7.3 development executable used the automatic CPU route, 22 workers and a 180-second budget per curve. Every saved proof passed the native verifier and an independent Python curve/subgroup and ECDSA audit. No proofs were submitted.

This is one target and one method per curve. The results add current solve evidence without replacing the three-day matched method comparison in the [running benchmark record](benchmarks.md). Process wall times include startup, beacon checks, target derivation, search, signing and proof output. Search luck, power and scheduling remain uncontrolled.

<!-- actual-solves:start -->

Snapshot: **2026-12-10**, `ecdlp 0.7.3`, **Intel(R) Core(TM) Ultra 7 155H**, 22 CPU workers.

Actual project dates: 2026-12-10; 1 fresh run per date/method. Budget 180 s plus 10 s process grace. No submissions.

Client SHA-256: `738334c736586fd0848888d7edf408accd0e4d9e34a74938a51f792160627099`. [Raw measurements and signed proof paths](benchmarks/cpu-2026-12-10-v0.7.3-daily/results.json).

Conditions: Other compute jobs stopped. Available CPU affinity mask retained. Power, thermals and caches uncontrolled; short sample, not sustained-load certification.

| Curve | Measured method | Time | Comparison coverage |
|---|---|---:|---|
| `ecdlp-36` | `auto` | 0.043 s | Single method measured |
| `ecdlp-52` | `auto` | 0.417 s | Single method measured |
| `ecdlp-64` | `auto` | 22.958 s | Single method measured |
| `ss-36` | `auto` | 0.067 s | Single method measured |
| `ss-52` | `auto` | 0.235 s | Single method measured |

Only one method was measured, so this snapshot establishes no method ranking.

| Curve | Method | Verified actual solves | Median complete wall time |
|---|---|---:|---:|
| `ecdlp-36` | `auto` | 1/1 | 0.043 s |
| `ecdlp-52` | `auto` | 1/1 | 0.417 s |
| `ecdlp-64` | `auto` | 1/1 | 22.958 s |
| `ss-36` | `auto` | 1/1 | 0.067 s |
| `ss-52` | `auto` | 1/1 | 0.235 s |

Medians require every scheduled challenge for that method to finish and verify. An unfinished run contributes no solve time. These are observed results on the listed rounds, not a guaranteed winner on another daily target.

<!-- actual-solves:end -->
