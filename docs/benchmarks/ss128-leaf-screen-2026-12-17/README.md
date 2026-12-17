# SS-128 early leaf screening, December 17

The Windows 11 i9-14900K workstation completed two matched pairs of original signed SS-128 targets with 16 CPU threads. The baseline was the published v0.7.47 CPU executable; the candidate applied early rejection of quartic norm cofactors that cannot produce a complete or one-missing-prime leaf. Each fresh process copied a generator-only descent forest, replayed the same certified field logs, derived the signed target, searched, and wrote a proof. The BN-96 CUDA daily search continued in the background. Pair order was reversed: candidate first on December 17, baseline first on December 15.

| Signed target | Baseline complete wall | Candidate complete wall | Baseline target compute | Candidate target compute | Target trials, baseline → candidate | Candidate trial-rate gain |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| December 17 | 200.769 s | 196.508 s | 37.003 s | 35.977 s | 223,761 → 224,833 | +3.345% |
| December 15 | 312.034 s | 307.332 s | 149.445 s | 145.070 s | 937,808 → 943,968 | +3.692% |

All four proofs reproduce the originally submitted public keys and signatures. They passed the released and candidate native verifiers plus an independent curve/subgroup/ECDSA audit. [The guarded run script](run.ps1), [exact executable/proof hashes and measurements](audited-results.json), and four proofs and process logs are archived here. Run `python scripts/audit_ss128_leaf_screen_2026_12_17.py --binary PATH_TO_CLIENT` to replay the proof, telemetry, and paired-target checks. The repeated historical targets were not resubmitted.

The candidate processed target trials 3.3–3.7% faster in these two complete pairs and reduced full process wall time by 4.3–4.7 seconds. Earlier certified field-log construction is excluded; each measured wall time includes its own certificate replay. These two targets do not establish a future solve-time distribution or a general descent method.
