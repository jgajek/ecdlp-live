# December 17 UTC: eight accepted signed solves

The Windows 11 i9-14900K and RTX 4090 workstation recovered and directly submitted eight original signed round 34887412 targets. The [eight proofs, site receipts and exact hashes](audited-results.json) pass the released native verifier and an independent curve/ECDSA audit in CI. The site accepted every listed submission.

| Curve | Method | Native compute | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-36 | CPU auto rescue | 0.010 s | 136.065 s | [#3490](https://ecdlp.live/proof/3490) |
| SS-36 | CPU auto rescue | 0.008 s | 137.043 s | [#3491](https://ecdlp.live/proof/3491) |
| ECDLP-52 | CUDA L2 rho | 0.373 s | 8.859 s | [#3479](https://ecdlp.live/proof/3479) |
| SS-52 | CUDA L2 rho | 0.525 s | 10.196 s | [#3482](https://ecdlp.live/proof/3482) |
| ECDLP-64 | CUDA L2 rho | 3.333 s | 14.855 s | [#3484](https://ecdlp.live/proof/3484) |
| SS-68 | CUDA L2 rho | 1.566 s | 17.354 s | [#3485](https://ecdlp.live/proof/3485) |
| ECDLP-80 | 75%-filled CUDA generator table | 2.258 s | 55.912 s | [#3487](https://ecdlp.live/proof/3487) |
| SS-128 | CPU certified smooth-lift | 74.457 s | 91.467 s | [#3488](https://ecdlp.live/proof/3488) |

The two 36-bit CUDA jobs stopped with [distinguished-point buffer overflow](ecdlp-36-gpu-failure.stderr.log) ([SS-36 log](ss-36-gpu-failure.stderr.log)); neither failed attempt is counted as a solve. The released CPU `auto` solver then made and independently verified the two proofs before direct workstation submission. Their site clocks include the recovery delay, so they do not measure CPU solve latency. The active daily profile was changed to use CPU `auto` for these two curves in future rounds.

The ECDLP-80 table was built and verified before this round. Its 2.258 s native compute time is a single favorable random-collision result; table construction, cache loading, beacon delivery and site arrival are separate costs. The SS-128 preloader started at 23:56:25 UTC, replayed certified field logs before the beacon, and saved its proof at 00:01:15 UTC. The 74.457 s native target timer excludes that prior replay and the older factor-base-log campaign. Its site clock includes arrival delay. BN-96 was still searching and ECDLP-96 was queued when these results were archived; neither has a completed proof in this record.
