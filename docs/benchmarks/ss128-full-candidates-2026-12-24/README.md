# SS-128 exact lift-candidate expansion, five signed targets

The RTX 4090 workstation's i9-14900K replayed five original, archived,
signed SS-128 targets. Both arms used the **same** optimized CPU executable
(SHA-256 `01acd50da00e93f35e863434144110d824d823788afb3b6d858b0fae1027fd9fa`),
16 workers pinned to logical CPUs 0–15, the same independently certified base
field logs, the same q4 14,346-log extension, and a fresh copy of the same
generator-only descent forest for each solve. Only the candidate roster changed:
16 reduced-basis singles/pairs versus all 40 ternary vectors up to sign. The
longer roster retains the old vectors, sorts all candidates by exact norm, and
checks the complete Frobenius congruence before using a candidate.

| Signed round | 16 candidates, solve | 40 candidates, solve | 16 trials/s | 40 trials/s |
| --- | ---: | ---: | ---: | ---: |
| December 20 | 9.348 s | 6.751 s | 269,922 | 341,699 |
| December 21 | 1.613 s | 3.055 s | 261,285 | 340,168 |
| December 22 | 19.115 s | 0.371 s | 268,585 | 261,086 |
| December 23 | 1.653 s | 0.478 s | 260,801 | 284,201 |
| December 24 | 8.541 s | 4.003 s | 272,069 | 342,719 |

The 40-vector arm won four of five solve times. Across the ten complete proofs,
it processed 4,950,642 candidate trials in 14.658 seconds, or 337,743
trials/s, versus 10,833,521 trials in 40.270 seconds, or 269,022 trials/s for
the baseline: **25.5% higher aggregate throughput**. The short December 22 and
23 solves include fixed costs and therefore give noisy per-proof rates. Their
large solve-time wins reflect where the random target happened to yield a
usable lift; five targets cannot establish an expected solve-time ratio. The
two longer comparisons and December 24 each show a 26–30% throughput gain.

Candidate expansion reduces exact lattice-basis builds per 40 tested norms,
while increasing cofactor screening work. The December 20 profile, for
example, records 157,701 completed baseline families and 57,670 expanded
families. Both profiles sum worker time rather than wall time. Certified-log
construction, extension replay, and preloading finish **before** each signed
proof timer. The active ECDLP-96 CUDA job ran concurrently throughout these
CPU trials. Historical proofs were saved locally and were not resubmitted.

All ten proof bytes and solver traces are in [evidence](evidence). The paired
arm order was baseline/full on December 20, 22, and 24; full/baseline on
December 21 and 23. Each pair has identical signed beacon, public key, message,
and signature. The [audit script](../../../scripts/audit_ss128_full_candidates_2026_12_24.py)
checks pinned proof and trace hashes, native proof verification, independent
original-curve ECDSA arithmetic, certified-log identity, candidate counts,
and paired target identity. Reproduce it with:

```powershell
python scripts/audit_ss128_full_candidates_2026_12_24.py --binary target/release/ecdlp.exe
```

The [guarded workstation launcher](run.ps1) records the exact command and
precomputation hashes. The 40-vector path becomes the default for 128-bit
quartic fields after this comparison; other field widths retain 16 candidates
pending their own complete signed-solve evidence. `ECDLP_QUARTIC_CANDIDATES=16`
or `40` can override the new default for controlled comparisons.

A separate [default-path December 24 proof](default-2026-12-24/proof.json)
used the default-selection source with **no** candidate override. Its optimized binary
hash is `aa6b2795580e4ac2ab9995a1319fe22a9a05c8cca470283b2aae187259df859f`;
the complete signed proof took 4.043 seconds and the trace shows the 40-vector
roster. The same audit checks this proof and its
[trace](default-2026-12-24/stderr.log), including the identical signed target.
The release also keys durable shift progress by roster, so a new 40-vector
search revisits families saved by an older 16-vector search; the 16-vector
override retains the older progress identity.
