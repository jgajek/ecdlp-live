# December 20 UTC: nine accepted original signed solves

The RTX 4090 workstation solved and directly submitted nine original targets for quicknet round `34973812`. Six prearmed CUDA sprint proofs used prepared public tables. The daily CUDA runner added ECDLP-80 and BN-96, and the separate CPU runner added SS-128. All nine site receipts and independently fetched proof bundles match the archived signed proofs. None set an all-time record. ECDLP-64 and BN-96 received first blood for their respective curves in this round.

| Curve | Method | Local beacon-to-proof | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-36 | Prepared CUDA BSGS | 323 ms | 552 ms | [#3650](https://ecdlp.live/proof/3650) |
| ECDLP-52 | Prepared CUDA BSGS | 338 ms | 573 ms | [#3654](https://ecdlp.live/proof/3654) |
| ECDLP-64 | CUDA fixed-generator table | 339 ms | 508 ms | [#3645](https://ecdlp.live/proof/3645) |
| SS-36 | Prepared CUDA BSGS | 244 ms | 279 ms | [#3658](https://ecdlp.live/proof/3658) |
| SS-52 | Prepared CUDA BSGS | 323 ms | 579 ms | [#3653](https://ecdlp.live/proof/3653) |
| SS-68 | CUDA fixed-generator table | 292 ms | 560 ms | [#3647](https://ecdlp.live/proof/3647) |

| Additional curve | Method | Local target interval | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-80 | CUDA 75%-filled fixed-generator table | 92.941 s after prepared cache load | 146.004 s | [#3682](https://ecdlp.live/proof/3682) |
| SS-128 | CPU certified field-log smooth lift | 15.643 s native compute | 30.495 s | [#3679](https://ecdlp.live/proof/3679) |
| BN-96 | CUDA cubic-orbit Pollard rho | 70,641.937 s native compute | 70,925.690 s | [#3710](https://ecdlp.live/proof/3710) |

The six sprint proofs came from the [drand next-round candidate](https://github.com/jgajek/ecdlp-live/pull/220), source commit `2925c88`, built as a v0.7.54 development executable with SHA-256 `83af84765ca30394c5fcef790344d06d3df9e847d1f284ec2cc5d91b45405778`. The [exact workstation launcher](sprint-launch.ps1) (SHA-256 `33CA6BA1F6089BEAEE867A53740AABDC3BFC43C2BD516F6345322A7E8D83CC94`) pinned that executable hash before starting all three sprint children. Its preparation and beacon-fetch clocks are recorded in each `sprint/*/*-outcome.json`; public table construction predates the sprint and is excluded. The signed beacon fetch took 198–199 ms in each child. Post-beacon proof work took 46–141 ms. ECDLP-96 shared the GPU during the sprint. These are distinct targets and concurrent runs, not matched algorithm comparisons; they establish a successful live trial of the next-round candidate, not an isolated speed gain from that source.

The ECDLP-80 runner verified and loaded an existing 75%-filled table in 38.825 s before reading the beacon. Its local online interval includes the signed target search and proof output, but excludes cache loading and the original public table build. The SS-128 interval includes certified-log replay, but excludes the earlier relation, linear-algebra and field-log campaign. BN-96 used the published v0.7.62 CUDA executable (SHA-256 `ef74c0be43be7fe5bff06e2560959605f32bc738cdc32caece81d16e9f57894c`) with 131,072 GPU threads, cubic orbit and 27 distinguished-point bits. Its complete proof reports 217,859,765,567,488 group operations at about 3.084 billion/s. The [compressed solver log](bn-96/bn-96.stderr.log.gz), [daily status and accepted receipt](bn-96/status.json), signed proof and [official bundle](published-bundles/3710.json) are archived. The longer site clock includes start, scheduling and submission delays; this individual stochastic solve does not establish an expected-time improvement over the earlier [December 17 BN-96 solve](../bn96-2026-12-17/README.md).

Run `python scripts/audit_daily_2026_12_20.py --binary PATH_TO_ECDLP` from the repository root. The audit independently checks all nine curve ECDSA signatures, runs the native verifier, and binds each receipt and official proof bundle to the exact proof, signed beacon and round. The [sprint launcher log](sprint-launch.log), child logs, daily status snapshots, proofs and published bundles preserve the source evidence.
