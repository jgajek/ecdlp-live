# Char3-163 duplicate-solver race, December 26 UTC

The i9-14900K / RTX 4090 workstation completed nine native CPU solves of
the same original signed Char3-163 target as [site proof #4026](https://ecdlp.live/proof/4026).
The published v0.7.94 QPA executable, public factor base, generator logs,
beacon and handle were identical in every trial. The RTX 4090 continued the
separate ECDLP-96 public-table build. These retrospective proofs were not
resubmitted.

Each single trial ran one 32-thread solver. Each race trial started two
16-thread solvers with separate proof locks and files, then measured when the
**first complete proof** was written. The six trials rotated modes as
single/race/race/single/single/race. Every solver was allowed to finish, so
all nine signed proofs are archived and verified. The native Layer 1 solver
seeds each thread deterministically from its thread ID, so the two processes
repeat the same search paths. This tests duplicate-process scheduling, not an
independently seeded portfolio.

| Mode | First proof ready, three complete trials | Median |
| --- | --- | ---: |
| One 32-thread solver | 15.030, 14.520, 12.722 s | **14.520 s** |
| Two concurrent 16-thread solvers | 23.777, 24.017, 23.329 s | 23.777 s |

The duplicate race was 63.8% slower by median first-proof-ready wall time on
this same target. Both 16-thread processes slowed substantially when run
together on this CPU. The current live sprint therefore keeps one 32-thread
Char3-163 solver and submits Char3-97 afterward. A different target could
change the stochastic solve time; these offline trials measure neither beacon
delivery nor site arrival.

[`raw-results.json`](raw-results.json) is the workstation harness output.
[`results.json`](results.json) adds explicit proof paths for the repository's
general evidence audit. [`run.ps1`](run.ps1) is the exact harness. To check
every signed proof and the reported medians:

```powershell
python docs/benchmarks/char3-163-race-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The native QPA backend retains [Gunnar Evermann's contributed code and
license](../../../third_party/gevermann/README.md).
