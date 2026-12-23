# December 23 UTC: eight accepted signed solves (interim snapshot)

The RTX 4090 workstation submitted eight original targets for quicknet round `35060212` by 00:02 UTC. The captured public overview credits `jgajek` with first blood on six curves: ECDLP-52, ECDLP-64, SS-36, SS-52, SS-68 and SS-128. The archived SS-52 receipt itself marks first blood false, while the public overview credits the handle; this audit verifies the handle-level standing without treating that receipt flag as proof of it. ECDLP-96 was still running when this snapshot was taken; BN-96 had no proof. This document records only completed solves.

| Curve | Method | Native compute | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | ---: |
| ECDLP-36 | CUDA BSGS | 16 ms | 609 ms | [#3847](https://ecdlp.live/proof/3847) |
| SS-36 | CUDA BSGS | 13 ms | 533 ms | [#3844](https://ecdlp.live/proof/3844) · first blood |
| ECDLP-52 | CUDA BSGS | 43 ms | 325 ms | [#3846](https://ecdlp.live/proof/3846) · first blood |
| SS-52 | CUDA BSGS | 41 ms | 591 ms | [#3855](https://ecdlp.live/proof/3855) · daily rank 1 |
| ECDLP-64 | Prepared CUDA table | 86 ms | 510 ms | [#3843](https://ecdlp.live/proof/3843) · first blood |
| SS-68 | Prepared CUDA table | 47 ms | 403 ms | [#3850](https://ecdlp.live/proof/3850) · first blood |
| ECDLP-80 | CUDA walk | 40.369 s | 93.907 s | [#3866](https://ecdlp.live/proof/3866) |
| SS-128 | Certified field logs, CPU | 1.676 s | 30.394 s | [#3863](https://ecdlp.live/proof/3863) · first blood |

The site clock includes beacon delivery, scheduling and submission. Native compute excludes preparation of public CUDA tables and certified SS-128 field logs. These are eight different signed targets, not matched repetitions or a solve-time distribution. None of the saved receipts claims an all-time record.

The six-curve sprint used the released v0.7.77 Windows CUDA executable (SHA-256 `38e9c9198d7a91c2c03a2dfe9f4e605dbeefaaaa28d9269cab94b31e3eb9e51b`); ECDLP-80 used released v0.7.65 (`91ac5ec94950e59d4b501281df9f9737584a6dd72566c322da393a05514a1cd8`); SS-128 used released v0.7.81 Windows CPU (`248f063a6328e1de84ead1b15b8afac9decccea4eb14f7c98f69c7a9c70ea7bd`). The official v0.7.82 Windows CUDA verifier (`3e777ec08c5703d1e3c479e4f7f7a2ed8eb7a99cc736b2a64f91fbcbaa7ecf8d`) and the independent Python ECDSA audit verified all eight saved proofs.

`daily/` and `ss-128/` retain signed proofs, beacons and status snapshots. `sprint/` retains the released sprint's per-curve method and phase records; `published-bundles/` holds independently downloaded public site verification bundles. Run `python scripts/audit_daily_artifact.py --artifact docs/benchmarks/daily-2026-12-23 --binary PATH_TO_ECDLP` from the repository root. The auditor binds each signed proof to its workstation receipt and site bundle, checks the sprint methods, and rejects omitted submitted jobs in the captured snapshots.

Later update: ECDLP-96 exhausted its 16-hour CUDA limit without a collision after 389,603,260,366,848 operations. Its checkpoint was retained. This did not add a completed solve to the eight-proof snapshot above.
