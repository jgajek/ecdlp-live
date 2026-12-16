# SS-128 deferred candidate identity check

These comparisons solve archived, original signed SS-128 targets on the Windows 11 RTX 4090 workstation's i9-14900K CPU. Each pair uses 16 CPU threads, the same certified field logs, a fresh generator-only forest, and the same round-derived search seed. The released v0.7.43 Windows CUDA executable is the CPU baseline (SHA-256 `c1ecc3b4a35a0e0d2025dd2167b295876345217d77ffe725e640524155354c05`). The ECDLP-96 CUDA search ran concurrently. Each variant ran in a fresh process, with baseline first. Complete wall time includes certified-log replay, signed-beacon verification, target search, and proof output; earlier relation and field-log construction and network submission are excluded.

The final change rejects unusable ordinary-search norms before evaluating the more expensive exact Frobenius field identity. It retains the original zero-lift and congruence checks for every potentially usable lift, verifies the field answer, and verifies the original curve scalar before signing a proof.

## Final revision

The exact final source built to SHA-256 `3683f873c3615732201b6c98b702003bccbbedb34a270caa640360fbfe4a84e8`. A fresh signed December 14 pair completed with the final binary:

| Signed target | Baseline wall | Final candidate wall | Baseline trials | Final candidate trials | Baseline trials/compute s | Final candidate trials/compute s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| December 14 | 206.295 s | 207.370 s | 146,327 | 145,287 | 3,292.7 | 3,312.2 |

The final candidate's trials per post-preload compute second rose 0.59% in this pair. Its complete wall time was 1.075 s slower, so this one solve does not establish a future latency gain. The exact [script, results, proofs, and logs](final-dec14/results.json) are archived.

## Earlier prototype

Before the final zero-lift ordering adjustment, a native prototype build (SHA-256 `c0882889bed844e4f5f894c265077eba434b7de411d5a0a9cec0cfdbee0d8528`) solved three signed targets:

| Signed target | Baseline wall | Candidate wall | Baseline trials | Candidate trials | Baseline trials/compute s | Candidate trials/compute s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| December 13 | 501.565 s | 502.203 s | 1,154,146 | 1,155,042 | 3,410.7 | 3,426.3 |
| December 14 | 208.336 s | 207.278 s | 145,431 | 145,015 | 3,291.9 | 3,302.0 |
| December 15 | 440.084 s | 439.069 s | 943,360 | 937,104 | 3,407.7 | 3,430.9 |

The prototype's trials per post-preload compute second rose by 0.46%, 0.31%, and 0.68%, respectively. Its complete wall time improved on two targets and regressed on one because parallel workers completed different numbers of trials. These small three-target differences do not establish a dependable future speedup, and they do not measure the exact final binary. All eight complete proofs in this archive passed native verification and the [independent ECDSA audit](independent-audit.log); each archived proof hash matches its workstation result manifest.

The exact workstation scripts, result manifests, proofs, and logs are in [December 13](dec13/results.json), [December 14](dec14/results.json), and [December 15](dec15/results.json). Each day's `benchmark.ps1` is the exact script used, including executable hashes, fresh-cache checks, and run limits. The signed targets were previously submitted; these retrospective repeat proofs were not resubmitted.
