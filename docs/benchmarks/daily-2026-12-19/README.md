# December 19 UTC: six accepted original signed sprint solves

The RTX 4090 workstation preloaded four CUDA BSGS tables and two fixed-generator tables before quicknet round `34945012`. It then verified that round's signed beacon, solved all six original daily targets, and submitted each proof directly to ecdlp.live. All six site outcomes are `accepted-outside-record`; none beat the standing all-time record.

| Curve | CUDA method | Local beacon-to-proof | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-36 | Prepared BSGS | 244 ms | 618 ms | [#3581](https://ecdlp.live/proof/3581) |
| ECDLP-52 | Prepared BSGS | 271 ms | 453 ms | [#3588](https://ecdlp.live/proof/3588) |
| ECDLP-64 | Prepared fixed-generator table | 263 ms | 276 ms | [#3578](https://ecdlp.live/proof/3578) |
| SS-36 | Prepared BSGS | 244 ms | 452 ms | [#3598](https://ecdlp.live/proof/3598) |
| SS-52 | Prepared BSGS | 267 ms | 300 ms | [#3585](https://ecdlp.live/proof/3585) |
| SS-68 | Prepared fixed-generator table | 263 ms | 452 ms | [#3596](https://ecdlp.live/proof/3596) |

The tagged v0.7.54 Windows CUDA executable had SHA-256 `54f6375ec5e561c9336bcab33d9c4b1012309ec764920c76dd5241df848eda7b`. The six `*-outcome.json` files contain the local and site clocks, proof IDs, methods, and receipts. Each signed proof, raw child log, launcher log, and independently fetched site proof bundle is archived here. The launcher copied the verified proofs into the persistent daily state for crash recovery. ECDLP-96 continued its separate GPU search throughout the sprint.

The signed-beacon fetch took about 220 ms in each child. Local post-beacon proof work took 24–51 ms. Public table construction happened earlier and is excluded from these online intervals; this run loaded the existing ECDLP-64 and SS-68 caches in 20.858 s and 17.763 s before midnight. ECDLP-36's submission response was uncertain, so the client reconciled it against published proof bundle #3581. The five other receipts came directly from submission responses. Different site arrival delays and random targets make this a six-curve daily result, not a matched algorithm speed comparison.

Run `python scripts/audit_daily_2026_12_19.py --binary PATH_TO_ECDLP` from the repository root. The audit independently checks the curve ECDSA signatures, runs the native verifier for the signed beacon and derived key, and binds every receipt and published site bundle to the exact proof and round.
