# SS-128 exact incremental Gram comparison, December 17

The i9-14900K Windows 11 workstation completed both original signed December 14 and 15 SS-128 targets with the scalar-Gram baseline and the incremental-Gram candidate, using 16 CPU threads. Each solve started a separate generator-only descent forest with the same certified field logs. The BN-96 CUDA daily search shared the workstation. The [guarded run script](run.ps1), [case manifest and executable/proof hashes](audited-results.json), and four proofs and logs are archived here. The proofs reproduce the original accepted public keys and signatures, passed the released v0.7.47 verifier and independent curve/ECDSA audit, and were not resubmitted.

| Signed target | Baseline complete wall | Candidate complete wall | Baseline target compute | Candidate target compute | Target trials, baseline → candidate | Candidate trial-rate change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| December 14 | 188.928 s | 185.835 s | 24.580 s | 24.065 s | 137,351 → 136,599 | +1.581% |
| December 15 | 327.224 s | 322.161 s | 164.952 s | 160.931 s | 982,560 → 981,040 | +2.340% |

The candidate finished both full solves 1.5–1.6% faster and processed target-search trials 1.6–2.3% faster. The pair order was reversed on December 15. The one-time certified field-log construction is excluded; each wall time includes fresh-process replay and target search. These are two retrospective paired targets, so they demonstrate a small observed benefit rather than an expected future solve-time distribution. Run `python scripts/audit_ss128_gram_incremental_2026_12_17.py --binary PATH_TO_RELEASED_CLIENT` to replay every proof, telemetry and paired-target check.
