# SS-128: smaller exact cofactor batches on signed targets

The Windows 11 i9-14900K / RTX 4090 workstation solved five original,
archived, signed SS-128 targets with both **40** and **16** norm cofactor
batches. Three of those targets were also solved with **8**-norm batches.
A separate no-override build solved December 24 to check the new default.
These are fourteen complete signed proofs; no historical proof was
resubmitted. The RTX 4090 continued its separate ECDLP-96 public-table build.

Each arm used 16 logical CPUs pinned to `0x0000ffff`, the same certified base
field logs and q4 extension, a fresh copy of the same generator-only descent
forest, and the same 40 sorted exact lift candidates per family. Only the
**number of norms sent to each batched cofactor GCD** changed. The source
still checks the full Frobenius congruence, certified field log and original
curve scalar before signing. Public log construction and preload occur before
the proof's `compute_ms` timer. All arms enabled the same optional quartic
phase profiler to expose trial and cofactor counts. Paired arm order was
16/40 on December 22, 24 and 23, and 40/16 on December 20 and 21. The
five dates ran in the order 22, 20, 24, 21, 23; the 8-norm arms followed.

| Signed UTC target | 40 norms | 16 norms | 8 norms |
| --- | ---: | ---: | ---: |
| December 20 | 6.703 s | **5.595 s** | 5.855 s |
| December 21 | 3.102 s | **2.617 s** | — |
| December 22 | 0.372 s | **0.325 s** | 0.344 s |
| December 23 | 0.490 s | **0.421 s** | — |
| December 24 | 3.967 s | **3.327 s** | 3.529 s |
| Five-target aggregate | 14.634 s, 339,552 trials/s | **12.285 s, 403,687 trials/s** | Not a five-target cohort |

Sixteen norms won all five matched compute times and raised aggregate
proof-normalized target trial rate by **18.9%**. Summed worker cofactor time
fell from 150.739 to 113.713 billion nanoseconds (24.6%). Trial counts
were 4,969,002 versus 4,959,298, respectively, so a different lucky search
path is not the main explanation for this throughput change. Eight norms was
slower than sixteen on each of its three matched targets. These finite
same-target observations do not establish a future solve-time distribution.

The no-override December 24 build solved the same signed target in **3.294 s**.
Its trace shows 101,130 cofactor calls across 33,703 completed families,
confirming roughly three groups per 40-candidate family with no batch-size
environment variable. The released behavior for non-128-bit quartic fields
remains one full-family batch. `ECDLP_QUARTIC_COFACTOR_BATCH=8|16|40`
allows controlled comparisons; the 128-bit default is now `16`.

The [evidence](evidence) contains all fourteen proofs, solver traces,
per-run summaries and stdout files. The transferred ZIP had SHA-256
`3349e10c19a08185daa02d1e1f88859c391d3bded62559ef06027e98ab27fbcf`.
The [manifest](manifest.json) pins every extracted file. The
[audit](audit.py) checks hashes, paired signed target identities, the
certified-log identity, cofactor-group counts, independent ECDSA arithmetic
and native proof verification:

```powershell
python docs/benchmarks/ss128-cofactor-batch-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The opt-in comparison executable SHA-256 is
`41f5583a905df9613d2d4754676462fce447738ed6480f6a3f728a9378c79d87`,
built from source commit `c06e6fd8762b3345b2c78525ec8fd6c6bbaf6c66`.
The no-override default executable SHA-256 is
`d0540e8370a4f0fc78fbc6034355bb0b79e1feb13178ebefd2f9205fe360db11`,
with source bytes committed at
`0f31a7b81b430960d2d5bfc76f43f104cdef71c6`. The
[matched harness](run.ps1) and [default check](run-default.ps1) hash-pin
those binaries, the q4 extension and generator forest before every solve.
