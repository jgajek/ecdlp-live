# December 10 UTC v0.7.5 actual daily CPU solves

These are five fresh solves of original ecdlp.live daily targets on the Intel Core Ultra 7 155H laptop. The CPU executable was built locally from the exact `v0.7.5` tag and used the automatic route, 22 workers, and a 180-second budget per curve. Each saved proof passed the native verifier and an independent Python curve/subgroup and ECDSA audit. No proofs were submitted.

This is one target and one method per curve. The results add current solve evidence without replacing the three-day matched method comparison in the [running benchmark record](benchmarks.md). Process wall times include startup, beacon checks, target derivation, search, signing, and proof output. The earlier [v0.7.4 snapshot](benchmarks-2026-12-10-v0.7.4.md) solved the same day's targets on the same laptop; these two single runs do not establish a version speedup.

<!-- actual-solves:start -->

Snapshot: **2026-12-10**, `ecdlp 0.7.5`, **Intel(R) Core(TM) Ultra 7 155H**, 22 CPU workers.

Actual project dates: 2026-12-10; 1 fresh run per date/method. Budget 180 s plus 10 s process grace. No submissions.

Client SHA-256: `679b050772528023fef51b340bb34a65be94b11000c459521bd7c407d486347a`. [Raw measurements and signed proof paths](benchmarks/cpu-2026-12-10-v0.7.5-daily/results.json).

Conditions: Windows 11 x64 laptop, Intel Core Ultra 7 155H, 22 workers. Exact tagged v0.7.5 source commit b6f0d9311f4bd61c9f208df9230f1a06cfb3cfed, locally built release CPU executable. Fresh process and empty scratch directory per signed daily challenge. No other local solver/compiler job; no submissions. CPU power, thermals, background OS activity and caches uncontrolled. Actual completed solves only.

| Curve | Measured method | Time | Comparison coverage |
|---|---|---:|---|
| `ecdlp-36` | `auto` | 0.045 s | Single method measured |
| `ecdlp-52` | `auto` | 0.544 s | Single method measured |
| `ecdlp-64` | `auto` | 26.572 s | Single method measured |
| `ss-36` | `auto` | 0.052 s | Single method measured |
| `ss-52` | `auto` | 0.255 s | Single method measured |

Only one method was measured, so this snapshot establishes no method ranking.

| Curve | Method | Verified actual solves | Median complete wall time |
|---|---|---:|---:|
| `ecdlp-36` | `auto` | 1/1 | 0.045 s |
| `ecdlp-52` | `auto` | 1/1 | 0.544 s |
| `ecdlp-64` | `auto` | 1/1 | 26.572 s |
| `ss-36` | `auto` | 1/1 | 0.052 s |
| `ss-52` | `auto` | 1/1 | 0.255 s |

Medians require every scheduled challenge for that method to finish and verify. An unfinished run contributes no solve time. These are observed results on the listed rounds, not a guaranteed winner on another daily target.

<!-- actual-solves:end -->
