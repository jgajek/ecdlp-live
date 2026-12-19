# December 19 UTC: eight accepted original signed solves

The RTX 4090 workstation preloaded four CUDA BSGS tables and two fixed-generator tables before quicknet round `34945012`. It then verified that round's signed beacon, solved six original daily targets, and submitted each proof directly to ecdlp.live. The persistent CUDA daily runner subsequently solved ECDLP-80, and the separate CPU runner solved SS-128. All eight proofs were accepted; none beat the standing all-time record.

| Curve | CUDA method | Local beacon-to-proof | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-36 | Prepared BSGS | 244 ms | 618 ms | [#3581](https://ecdlp.live/proof/3581) |
| ECDLP-52 | Prepared BSGS | 271 ms | 453 ms | [#3588](https://ecdlp.live/proof/3588) |
| ECDLP-64 | Prepared fixed-generator table | 263 ms | 276 ms | [#3578](https://ecdlp.live/proof/3578) |
| SS-36 | Prepared BSGS | 244 ms | 452 ms | [#3598](https://ecdlp.live/proof/3598) |
| SS-52 | Prepared BSGS | 267 ms | 300 ms | [#3585](https://ecdlp.live/proof/3585) |
| SS-68 | Prepared fixed-generator table | 263 ms | 452 ms | [#3596](https://ecdlp.live/proof/3596) |

| Additional curve | Method | Local target interval | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-80 | CUDA fixed-generator table | 50.130 s after beacon read | 105.839 s | [#3617](https://ecdlp.live/proof/3617) |
| SS-128 | CPU certified field-log smooth lift | 413.008 s native run | 413.997 s | [#3621](https://ecdlp.live/proof/3621) |

The six sprint proofs came from tagged v0.7.54 Windows CUDA, SHA-256 `54f6375ec5e561c9336bcab33d9c4b1012309ec764920c76dd5241df848eda7b`. ECDLP-80 came from tagged v0.7.45 CUDA and SS-128 from tagged v0.7.48 CPU; their exact executable hashes are in the [December 18 record](../daily-2026-12-18/README.md). The six `*-outcome.json` files contain sprint clocks, proof IDs, methods, and receipts. Each signed proof, raw child log, launcher log, daily status snapshot, and independently fetched site proof bundle is archived here. The launcher copied the verified sprint proofs into persistent daily state for crash recovery. ECDLP-96 continued its separate GPU search throughout the sprint.

The sprint's signed-beacon fetch took about 220 ms in each child. Local post-beacon proof work took 24–51 ms. Public table construction happened earlier and is excluded from these online intervals; this run loaded the existing ECDLP-64 and SS-68 caches in 20.858 s and 17.763 s before midnight. ECDLP-80 loaded its existing 75%-filled public table in 43.754 s before reading the beacon; its 50.130 s local online timer excludes that load, while its 105.839 s site clock includes it and the delayed start. SS-128's 413.008 s native timer includes certified-log replay but excludes the earlier relation, linear-algebra and field-log campaign. ECDLP-36's submission response was uncertain, so the client reconciled it against published proof bundle #3581. The other receipts came directly from submission responses. Different site arrival delays and random targets make this a daily result, not a matched algorithm speed comparison.

Run `python scripts/audit_daily_2026_12_19.py --binary PATH_TO_ECDLP` from the repository root. The audit independently checks all eight curve ECDSA signatures, runs the native verifier for the signed beacon and derived key, and binds every receipt and published site bundle to the exact proof and round.
