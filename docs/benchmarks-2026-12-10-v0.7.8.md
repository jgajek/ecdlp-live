# December 10 UTC v0.7.8 packaged CPU actual daily solves

These are five fresh solves of original ecdlp.live daily targets on the Intel Core Ultra 7 155H laptop. The executable came from the [published Windows CPU v0.7.8 archive](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.8), whose downloaded SHA-256 `80488940fe1417325bfa303b71a584de983831647d7b4cd58ef91bb802b36bf2` matched SHA256SUMS. Its `SOURCE.txt` identifies merged commit `31fa8d1f8ed46af78f72586813df3e1864f0fb03`. The automatic route used 22 workers and a 180-second budget per curve. Every proof passed native beacon, target and signature verification plus an independent Python curve, subgroup and ECDSA audit. Nothing was submitted.

Each case started a new client process with an empty working directory. Process wall time includes startup, beacon checks, target derivation, search, signing and proof output. This is one target and one method per curve, so it adds packaged-binary solve evidence without replacing the three-day matched method comparison in the [running benchmark record](benchmarks.md). Earlier released versions solved the same day's targets; differences between single randomized runs do not establish a version speedup.

<!-- actual-solves:start -->

Snapshot: **2026-12-10**, `ecdlp 0.7.8`, **Intel(R) Core(TM) Ultra 7 155H**, 22 CPU workers.

Actual project dates: 2026-12-10; 1 fresh run per date/method. Budget 180 s plus 10 s process grace. No submissions.

Client SHA-256: `47190d7f0a66a84e47b673148c4257cf176305d3504d290b64d30c5f6aa4039a`. [Raw measurements and signed proof paths](benchmarks/cpu-2026-12-10-v0.7.8-release/results.json).

Conditions: Published v0.7.8 Windows CPU archive, SHA256SUMS verified. Intel Core Ultra 7 155H Windows 11 x64, 22 workers. Fresh process and scratch per signed daily challenge. No other solver or compiler running; no submissions. Thermals and background OS activity uncontrolled.

| Curve | Measured method | Time | Comparison coverage |
|---|---|---:|---|
| `ecdlp-36` | `auto` | 0.042 s | Single method measured |
| `ecdlp-52` | `auto` | 0.620 s | Single method measured |
| `ecdlp-64` | `auto` | 31.085 s | Single method measured |
| `ss-36` | `auto` | 0.062 s | Single method measured |
| `ss-52` | `auto` | 0.318 s | Single method measured |

Only one method was measured, so this snapshot establishes no method ranking.

| Curve | Method | Verified actual solves | Median complete wall time |
|---|---|---:|---:|
| `ecdlp-36` | `auto` | 1/1 | 0.042 s |
| `ecdlp-52` | `auto` | 1/1 | 0.620 s |
| `ecdlp-64` | `auto` | 1/1 | 31.085 s |
| `ss-36` | `auto` | 1/1 | 0.062 s |
| `ss-52` | `auto` | 1/1 | 0.318 s |

Medians require every scheduled challenge for that method to finish and verify. An unfinished run contributes no solve time. These are observed results on the listed rounds, not a guaranteed winner on another daily target.

<!-- actual-solves:end -->
