# December 22 UTC: nine accepted signed solves

The RTX 4090 workstation solved and directly submitted nine original targets for quicknet round `35031412`. Eight used the CUDA daily runner; SS-128 used certified field logs preloaded on the CPU before midnight, then the released v0.7.77 native solver. The first eight proofs arrived by 00:02 UTC. ECDLP-96 later completed a long, checkpointed CUDA search and was accepted as the day's first ECDLP-96 submission. BN-96 was running when the updated snapshot was captured.

| Curve | Native compute in proof | Site midnight-to-arrival | Accepted proof |
| --- | ---: | ---: | ---: |
| ECDLP-36 | 13 ms | 1.233 s | [#3791](https://ecdlp.live/proof/3791) |
| SS-36 | 14 ms | 2.146 s | [#3792](https://ecdlp.live/proof/3792) |
| ECDLP-52 | 1.072 s | 4.346 s | [#3795](https://ecdlp.live/proof/3795) |
| SS-52 | 711 ms | 6.135 s | [#3796](https://ecdlp.live/proof/3796) |
| ECDLP-64 | 4.709 s | 11.831 s | [#3798](https://ecdlp.live/proof/3798) |
| SS-68 | 1.351 s | 13.872 s | [#3801](https://ecdlp.live/proof/3801) |
| ECDLP-80 | 73.361 s | 129.559 s | [#3808](https://ecdlp.live/proof/3808) |
| ECDLP-96 | 20.537 h | 20.575 h | [#3834](https://ecdlp.live/proof/3834) · first blood |
| SS-128 | 22.172 s | 30.321 s | [#3806](https://ecdlp.live/proof/3806) |

The site clock starts at midnight UTC and includes beacon delivery, scheduling and submission. The native compute timer excludes earlier public-table and certified-field-log preparation. The ECDLP-96 proof records 458,194,013,913,088 group operations, 131,072 CUDA threads and 73,934.816 seconds of cumulative compute. These are distinct signed targets, not matched algorithm comparisons or a solve-time distribution. No all-time record was set in these nine receipts.

The `daily/` and `ss-128/` directories retain the original signed proofs, drand beacons, workstation status snapshots and a lossless [ECDLP-96 solver log archive](daily/ecdlp-96.stderr.log.gz). `published-bundles/` contains the site's public verification bundles fetched independently by proof ID. Run `python scripts/audit_daily_2026_12_22.py --binary PATH_TO_ECDLP` from the repository root. The audit independently checks each curve signature, runs the native verifier, and binds the local proof and site receipt to the corresponding public bundle.
