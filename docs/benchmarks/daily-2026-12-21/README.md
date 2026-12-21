# December 21 UTC: nine accepted signed solves

The RTX 4090 workstation solved and directly submitted nine original targets for quicknet round `35002612`. Six proofs reached the site in under one second. The longer ECDLP-80, SS-128 and BN-96 solves were also accepted; BN-96 received first blood for its curve. ECDLP-96 was still running when this archive was captured and is **not** counted as a solve here.

| Curve | Native compute reported in proof | Site midnight-to-arrival | Accepted proof |
| --- | ---: | ---: | ---: |
| ECDLP-36 | 15 ms | 607 ms | [#3726](https://ecdlp.live/proof/3726) |
| SS-36 | 17 ms | 294 ms | [#3720](https://ecdlp.live/proof/3720) |
| ECDLP-52 | 683 ms | 475 ms | [#3727](https://ecdlp.live/proof/3727) |
| SS-52 | 23 ms | 294 ms | [#3722](https://ecdlp.live/proof/3722) |
| ECDLP-64 | 76 ms | 691 ms | [#3732](https://ecdlp.live/proof/3732) |
| SS-68 | 60 ms | 338 ms | [#3717](https://ecdlp.live/proof/3717) |
| ECDLP-80 | 57.337 s | 111.431 s | [#3760](https://ecdlp.live/proof/3760) |
| SS-128 | 11.997 s | 30.354 s | [#3757](https://ecdlp.live/proof/3757) |
| BN-96 | 16,495.571 s | 16,608.478 s | [#3777](https://ecdlp.live/proof/3777) |

Compute time and site clock have different origins. Some small-curve submissions were reconciled from published proof bundles after an uncertain response, so their archived receipts do not retain complete local submission timing. In particular, ECDLP-52 reports 683 ms of native compute but a 475 ms site clock; these should not be subtracted or compared as if they used the same timer. Public table construction and SS-128 field-log precomputation happened before this round and are excluded. These are distinct targets and are not matched algorithm comparisons.

The `daily/` and `ss-128/` directories contain the signed drand beacons, original signed proofs and workstation status snapshots. `published-bundles/` contains the official site bundles fetched independently by proof ID. Run `python scripts/audit_daily_2026_12_21.py --binary PATH_TO_ECDLP` from the repository root. The audit checks each curve signature independently, runs the native verifier, and binds the local proof, workstation receipt and public bundle to the same round, key and signature.
