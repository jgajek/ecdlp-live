# December 9, 2026 daily CPU solves

These are fresh `auto` runs against the real December 9 UTC ecdlp.live targets on the Intel Core Ultra 7 155H laptop. One run per curve establishes a verified observed time, not a ranking against other methods or a typical runtime. The five small-curve solves use the locally built v0.7.2 release executable, 22 CPU workers and no concurrent solver or compiler jobs. The harness includes process startup, search, signing and proof output in wall time, then checks each signed proof with the native verifier and independent Python arithmetic. No proof was submitted.

<!-- actual-solves:start -->

Snapshot: **2026-12-09**, `ecdlp 0.7.2`, **Intel(R) Core(TM) Ultra 7 155H**, 22 CPU workers.

Actual project dates: 2026-12-09; 1 fresh run per date/method. Budget 180 s plus 10 s process grace. No submissions.

Client SHA-256: `1420fc21bd8afd9b88fb7fd23d59dd4721f77b0566ccc43c373d04f0bfc29bc7`. [Raw measurements and signed proof paths](benchmarks/cpu-2026-12-09-v0.7.2-daily/results.json).

Conditions: Windows 11 x64 laptop, Intel Core Ultra 7 155H, 22 workers. Locally built v0.7.2 release binary. No concurrent solver/compiler jobs. Fresh process and empty scratch directory per daily challenge. CPU power, thermals, OS activity and caches uncontrolled. Actual solves only; no submissions.

| Curve | Measured method | Time | Comparison coverage |
|---|---|---:|---|
| `ecdlp-36` | `auto` | 0.041 s | Single method measured |
| `ecdlp-52` | `auto` | 0.256 s | Single method measured |
| `ecdlp-64` | `auto` | 12.435 s | Single method measured |
| `ss-36` | `auto` | 0.041 s | Single method measured |
| `ss-52` | `auto` | 0.353 s | Single method measured |

Only one method was measured, so this snapshot establishes no method ranking.

| Curve | Method | Verified actual solves | Median complete wall time |
|---|---|---:|---:|
| `ecdlp-36` | `auto` | 1/1 | 0.041 s |
| `ecdlp-52` | `auto` | 1/1 | 0.256 s |
| `ecdlp-64` | `auto` | 1/1 | 12.435 s |
| `ss-36` | `auto` | 1/1 | 0.041 s |
| `ss-52` | `auto` | 1/1 | 0.353 s |

Medians require every scheduled challenge for that method to finish and verify. An unfinished run contributes no solve time. These are observed results on the listed rounds, not a guaranteed winner on another daily target.

<!-- actual-solves:end -->
