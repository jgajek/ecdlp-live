# December 18 UTC: eight accepted original signed solves

The RTX 4090 workstation completed and directly submitted eight original signed December 18 targets for handle `jgajek`. The six-curve sprint started before midnight with public tables prepared or loaded, then read the new signed beacon. ECDLP-80 followed through the persistent GPU daily runner using its verified public generator cache; SS-128 followed through the CPU runner using preloaded certified field logarithms. Every archived proof passes native verification and an independent ECDSA/curve audit; [the audit script](../../../scripts/audit_daily_2026_12_18.py) also binds each proof to its exact site receipt. None was an all-time record at acceptance.

| Curve | Method | Local beacon-to-proof | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-36 | Prepared CUDA BSGS | 264 ms | 559 ms | [#3534](https://ecdlp.live/proof/3534) |
| SS-36 | Prepared CUDA BSGS | 279 ms | 295 ms | [#3540](https://ecdlp.live/proof/3540) |
| ECDLP-52 | Prepared CUDA BSGS | 301 ms | 324 ms | [#3538](https://ecdlp.live/proof/3538) |
| SS-52 | Prepared CUDA BSGS | 296 ms | 311 ms | [#3527](https://ecdlp.live/proof/3527) |
| ECDLP-64 | Prepared CUDA fixed-generator table | 291 ms | 550 ms | [#3541](https://ecdlp.live/proof/3541) |
| SS-68 | Prepared CUDA fixed-generator table | 262 ms | 505 ms | [#3525](https://ecdlp.live/proof/3525) |
| ECDLP-80 | CUDA fixed-generator table | 74,782 ms native compute | 119,809 ms | [#3555](https://ecdlp.live/proof/3555) |
| SS-128 | CPU certified field-log smooth lift | 15,762 ms native compute | 30,428 ms | [#3552](https://ecdlp.live/proof/3552) |

The six sprint outcomes and raw component logs are in `small/`, `ecdlp-64/`, `ss-68/` and this directory. Local beacon-to-proof starts when the signed beacon is read, so it excludes public preparation. The ECDLP-64 and SS-68 outcome files report 21.593 and 18.535 seconds of cache preparation during the pre-beacon window; older construction of those public caches is excluded. ECDLP-80's proof reports native compute time, while its site clock includes the later start, loading the public cache, solving and submission. SS-128's native timer includes replaying its certified logs, but excludes the earlier relation collection and linear algebra campaign. These are individual completed targets, not method medians or a comparison under equal GPU occupancy.

The six sprint proofs came from tagged v0.7.49 (executable SHA-256 `da94deaf30e44be9f9fa1984ae80793a76c0d70aa53885951fdc45e67d34e2f4`). ECDLP-80 came from tagged v0.7.45 (SHA-256 `7d3c7ba9ce63e2f9fbcec314d76e54cf2f7e77319532da4bdbd8b10feb94f7fc`), and SS-128 from tagged v0.7.48 CPU (SHA-256 `06d6a3dcc15884fdf0f7ac54bfe130e749164ea4a7317c6e6ac2dcc5a9864366`). The saved `status-at-80.json` contains site receipt #3555 and reconciliation status for the six sprint submissions; `ss-128/status.json` contains receipt #3552.
