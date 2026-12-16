# December 16 signed workstation solves

Eight original signed December 16 UTC targets, drand round 34858612 and handle `jgajek`, were solved on the Windows 11 i9-14900K / RTX 4090 workstation, verified locally and accepted by ecdlp.live. The [eight proof files](proofs), [six sprint outcomes](sprint-outcomes), [ECDLP-80 receipt](ecdlp-80-receipt.json) and [SS-128 receipt](ss-128-receipt.json) are archived. `scripts/audit_daily_2026_12_16.py` checks every proof with the native verifier and an independent curve/ECDSA audit, then matches its identity to the site receipt.

The six prearmed CUDA sprint solves used the v0.7.35 Windows CUDA executable, SHA-256 `5ecc67c8d3d36cbb861a86452c994b73a26fa11df90ee0fad7b80ed94c71f2aa`. Their local clock starts when the signed beacon was available and ends when the proof was ready; the site clock runs from midnight UTC to accepted arrival.

| Curve | CUDA method | Local proof ready | Site accepted |
| --- | --- | ---: | ---: |
| `ecdlp-36` | BSGS | 289 ms | [303 ms, #3403](https://ecdlp.live/proof/3403) |
| `ecdlp-52` | BSGS | 310 ms | [336 ms, #3398](https://ecdlp.live/proof/3398) |
| `ecdlp-64` | Fixed generator | 359 ms | [385 ms, #3397](https://ecdlp.live/proof/3397) |
| `ss-36` | BSGS | 281 ms | [575 ms, #3393](https://ecdlp.live/proof/3393) |
| `ss-52` | BSGS | 298 ms | [566 ms, #3394](https://ecdlp.live/proof/3394) |
| `ss-68` | Fixed generator | 328 ms | [349 ms, #3390](https://ecdlp.live/proof/3390) |

Two longer searches completed and were submitted separately. Their **native compute timers** are not the sprint's beacon-to-proof clock, and their site times include pre-run delay, setup and submission.

| Curve | Workstation method | Native target-run timer | Site accepted |
| --- | --- | ---: | ---: |
| `ss-128` | v0.7.37 native NFS, certified logs and smooth lift | 1,052.099 s | [1,385.600 s, #3425](https://ecdlp.live/proof/3425) |
| `ecdlp-80` | CUDA L2 rho, post-v0.7.39 development build | 1,340.507 s; 3.312 trillion ops | [4,004.653 s, #3428](https://ecdlp.live/proof/3428) |

The SS-128 CPU binary has SHA-256 `3af37e143534d69a21a19f5f315c07ade72dae72e722f0a3b3a88a72c7bc02be`; its prior certified-log construction is excluded. The ECDLP-80 binary has SHA-256 `814f331ffed11f6933f1e58c8fbc4be0357cfc020769df6dec0de4b91d32778d`. Its proof-normalized rate was 2.470 billion group operations per second while an ECDLP-96 search shared the GPU. An earlier ECDLP-80 attempt built a new 16 GiB fixed-generator table and a cached attempt exhausted its search window; neither produced a proof, so neither is a benchmark solve. Those attempts and daily-runner recovery account for part of the longer site clock. These eight individual solves do not establish a median or a record-breaking method.

A later [v0.7.41 fixed-generator run](ecdlp-80-precomputed-v0.7.41.json) independently solved **the same signed ECDLP-80 target** with a previously verified 17.18 GB public table. It loaded the table in 33.723 s and completed its target search in 943.019 s while ECDLP-96 still shared the GPU. Its ten-minute predecessor timed out; the fresh 30-minute-budget run solved. The native and independent audits passed. Submission returned `reconciled: true` with the existing [#3428](https://ecdlp.live/proof/3428) receipt because the signature is deterministic, so it did not create a ninth leaderboard entry. The 943 s and 1,341 s native timers are individual stochastic runs, not a method ranking; public-table construction and site arrival time are excluded from this comparison.

An opt-in [75%-filled public table](ecdlp-80-precomputed-fill75.json) stored 805,306,368 endpoints in the same 16 GiB GPU allocation, versus 536,870,912 at the default 50% fill. Its separate build took 1,590.054 s while ECDLP-96 shared the GPU; a fresh-process reload verified the 17,179,869,268-byte cache in 30.248 s. The changed CUDA client independently solved the **same original signed ECDLP-80 target** in 310.295 s after loading the table in 29.901 s. Its [archived proof](proofs/ecdlp-80-precomputed-fill75.json) passed native and independent ECDSA audits and matches the earlier submitted signature. This retrospective run was not resubmitted. The 310.295 s versus 943.019 s observation is one random collision per fill level under concurrent GPU load, so it does not establish a reliable speedup or justify changing the default yet.

Tagged v0.7.45 then [rebuilt and verified a 75%-filled table](ecdlp-80-precomputed-fill75-v0.7.45.json) on the same RTX 4090, with SHA-256 `3a3cf6d6f48965b6bc427a0a971e604112afac64e2387545a3d9204fbc319079`. Public construction took 1,614.586 s while BN-96 searched concurrently. The released client loaded that cache in 40.790 s and completed the **same signed December 16 ECDLP-80 target** in 310.151 s online, with a 310.142 s native compute timer. Its [proof](proofs/ecdlp-80-precomputed-fill75-v0.7.45.json) passed the released verifier and independent curve/ECDSA audit; beacon, public key, message and deterministic signature match the earlier site-accepted [#3428](https://ecdlp.live/proof/3428). This retrospective repeat was not submitted again. The 310.151 s and prior development 310.295 s observations are one collision each on the same target, so their difference does not establish a version speedup. Build, reload and online clocks remain separate.

The released binary then solved the [different signed December 15 target at both fill levels](../ecdlp80-fill-pair-2026-12-16/audited-results.json): 75% fill took 215.450 s online and 50% fill took 188.554 s online. Both proofs match the site's earlier accepted deterministic signature, passed native and independent audits, and were saved without duplicate submission. The reversal across two targets makes the fill-level ranking uncertain.
