# SS-128: 40 versus 80 exact lift candidates

The i9-14900K/RTX 4090 workstation completed both arms on each of ten
archived, original signed SS-128 targets. The CPU used 16 threads pinned to
logical CPUs 0–15 while the daily ECDLP-96 CUDA job continued. Both arms used
the same optimized Windows executable (SHA-256
`3c060d367f59758d4eeaa79cba51b7fdc0f40f436aa310432795c6c20d1b92ae`),
the same independently certified base logs, the q4 14,346-log extension, and
fresh copies of the same generator-only descent forest. Only
`ECDLP_QUARTIC_CANDIDATES` changed from `40` to `80`.

The opt-in 80-vector roster contains **every** released ternary lift and the
40 shortest distinct additional lifts whose basis coefficients lie in
`[-2, 2]`. Both rosters sort by exact norm and retain the complete Frobenius
and final field-log checks. Separate progress identities prevent a wider run
from silently skipping families saved by an earlier roster. The experimental
[source patch](candidate.patch) applies to base commit
`b12b68e30723b05b81bc24172610b10569dc2d87` and has SHA-256
`b0f35bca87a378d59769d1f9877a0f70cc5dc2668f8b376a5a2ab4afc04b7a80`.
It is preserved for reproduction; the release default remains 40.

| Signed round | 40 lifts, target compute | 80 lifts, target compute | 40 trials/s | 80 trials/s |
| --- | ---: | ---: | ---: | ---: |
| December 15 | **6.866 s** | 13.052 s | 341,891 | 360,586 |
| December 16 | **7.592 s** | 14.325 s | 342,632 | 362,066 |
| December 17 | **1.594 s** | 2.915 s | 328,392 | 353,574 |
| December 18 | **0.722 s** | 1.230 s | 301,389 | 339,840 |
| December 19 | **4.836 s** | 9.175 s | 340,517 | 360,173 |
| December 20 | 6.811 s | **2.823 s** | 338,713 | 354,707 |
| December 21 | **3.087 s** | 6.091 s | 336,771 | 357,435 |
| December 22 | **0.374 s** | 0.614 s | 262,949 | 313,318 |
| December 23 | **0.491 s** | 0.840 s | 283,275 | 328,774 |
| December 24 | **4.009 s** | 7.609 s | 341,329 | 357,699 |

The 80-vector arm processed 21,014,976 target trials in 58.674 seconds
(358,165 trials/s), versus 12,288,888 in 36.382 seconds (337,774 trials/s)
for 40 vectors. That is **6.0% higher aggregate trial throughput**, but 80
vectors won only one of ten complete solve times. On the other nine targets,
the searches stopped after similar numbers of basis families, so testing
twice as many vectors mainly added cofactor work. Across all twenty traces,
80 vectors used 647.7 billion summed worker nanoseconds in cofactor screening
versus 377.7 billion for 40. These are stochastic historical targets; ten
pairs still do not establish an expected-time ratio.

The [evidence](evidence) contains all twenty proofs, native solver logs, and
per-solve hashes. The workstation archive transferred here had SHA-256
`9514cc6c7b2e55d6d5eac751986899f53565ae53dac35df74fd8bffa5ec5fa21`.
The [audit](../../../scripts/audit_ss128_80_candidates_2026_12_24.py)
checks the pinned proof and trace hashes, native proof verification,
independent original-curve ECDSA arithmetic, certified-log identity, candidate
counts, and identical signed targets within each pair. Run it with:

```powershell
python scripts/audit_ss128_80_candidates_2026_12_24.py --binary target/release/ecdlp.exe
```

The [guarded workstation launcher](run.ps1) records the exact command,
precomputation hashes, CPU placement, and roster selection. The run order was
80/40 on December 15, 17, 19, 20 and 22, and 40/80 on December 16, 18, 21,
23 and 24. Preload
and certified-log construction occurred before the proof timer; no historical
proof was resubmitted. We retain 40 as the SS-128 default.
