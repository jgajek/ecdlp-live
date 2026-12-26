# SS-128: nearby exact cofactor batch sizes on signed targets

The released SS-128 solver groups 40 exact lift candidates into **16**-norm
batches for the exact cofactor GCD. This experiment tested **12**, **16** and
**20** norms per batch on two archived original signed daily targets. It
completed six full solves on the Windows 11 i9-14900K / RTX 4090 workstation
while the separate ECDLP-96 public-table builder continued on the GPU.
Historical proofs were not resubmitted.

Every arm used the same experimental executable, 16 logical CPUs pinned to
`0x0000ffff`, certified base and q4 field logs, a fresh copy of the same
generator-only descent forest, and 40 sorted exact lifts per family. Only the
batch-size environment variable changed. The proof's `compute_ms` excludes certified-log construction
and preload, so this compares the online signed target search, not total
preparation time. The solver still checked the full Frobenius congruence,
certified field logarithm and original curve scalar before signing.

| Signed UTC target | 12 norms | 16 norms | 20 norms |
| --- | ---: | ---: | ---: |
| December 22 proof compute | 0.332 s | **0.325 s** | 0.340 s |
| December 22 target trials/s | 299,551 | 299,172 | **304,362** |
| December 24 proof compute | 3.416 s | 3.363 s | **3.332 s** |
| December 24 target trials/s | 398,374 | 407,054 | **407,325** |
| Two-target aggregate target trials/s | 389,620 | 397,547 | **397,791** |

The 20-norm arm raised aggregate trial rate by just **0.06%** against 16,
while it lost the short target's complete proof time. Twelve lost aggregate
rate by **1.99%**. Random search paths vary slightly across arms, and two
targets cannot establish a durable gain this small. **Keep the released
16-norm default**; do not expand the production option set on this evidence.

The [evidence](evidence) contains all six original signed proofs, solver
traces, per-run summaries and stdout files. The transferred ZIP had SHA-256
`7fe03a13323cd8136bfb4286914fa14c8ee604eead07ca1bb690da554aa92e8d`.
The [manifest](manifest.json) pins every archived byte, the experimental
executable hash, [source patch](source.patch) against base commit
`3199a244582976ef54a46af67e687a457f0bbf2d`, and the
[replay harness](run.ps1). The experimental executable SHA-256 is
`f00f48c69e4364e840c2bfc9ac121091150d70b15975f8d140279b19a46a041e`.
Each proof passed the tagged v0.7.101 native verifier and independent ECDSA
audit, and matched the previously accepted signature and public key for its
historical target. The [audit](audit.py) repeats those checks and recomputes
the throughputs:

```powershell
python docs/benchmarks/ss128-batch-near-2026-12-26/audit.py --binary target/release/ecdlp.exe
```
