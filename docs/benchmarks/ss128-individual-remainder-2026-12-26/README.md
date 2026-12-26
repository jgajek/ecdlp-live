# SS-128: individual prime-product remainders lose to batches

The released SS-128 target search reduces the fixed squarefree prime product
modulo a combined product of 16 exact lift norms, then extracts each norm's
cofactor. An isolated candidate reduced that same prime product separately
modulo every norm. Both paths are exact and produce the same signed target;
the question was whether smaller individual divisions would be faster.

The i9-14900K / RTX 4090 workstation completed four original signed solves
of two archived daily SS-128 targets while its separate ECDLP-96 GPU public
table continued building. Each arm used the **same experimental executable**,
16 logical CPUs pinned to `0x0000ffff`, 40 sorted candidate norms per family,
the same certified base and q4 field logs, and a fresh copy of the same
generator-only descent forest. Only the cofactor path changed. December 22 ran
batch then individual; December 24 reversed the order. Certified-log
construction and each run's preload are outside the proof's `compute_ms`.

| Signed target | Batch-16 compute | Individual compute | Batch trials/s | Individual trials/s | Cofactor CPU, batch → individual |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dec 22 | 0.325 s | 0.668 s | 294,791 | 144,957 (**−50.8%**) | 2.160 → 7.643 billion ns |
| Dec 24 | 3.322 s | 8.644 s | 409,749 | 158,059 (**−61.4%**) | 31.182 → 116.400 billion ns |

The candidate lost both same-target comparisons. Its aggregate cofactor phase
was 3.54× and 3.73× as costly, consistent with repeatedly reducing the large
fixed prime product. These two targets are enough to reject this candidate;
they do not estimate the distribution of future solve times. **Keep the
released 16-norm batch default.** No archived proof was resubmitted.

The [manifest](manifest.json) pins all four proofs, solver traces, results,
the [run harness](run.ps1), experimental executable SHA-256, and the
[experimental source patch](source.patch) against base commit
`3199a244582976ef54a46af67e687a457f0bbf2d`. The transferred evidence
ZIP had SHA-256
`38a7374216984ed13b46523f98f74a0a41e97134f8940deb355edbb2a4422a94`.
The patch's exact-cofactor unit test passed before the signed solves.
Each proof passed the tagged v0.7.101 native verifier and an independent
ECDSA audit, and matched the previously accepted signature and public key for
its historical signed target. The [audit](audit.py) repeats those checks and
recomputes both throughput ratios:

```powershell
python docs/benchmarks/ss128-individual-remainder-2026-12-26/audit.py --binary target/release/ecdlp.exe
```
