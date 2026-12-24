# December 24 UTC: eight accepted signed solves (interim snapshot)

The RTX 4090 workstation submitted eight original signed targets for round
`35089012`. Six prearmed CUDA sprint workers finished within five seconds of
midnight; the preloaded SS-128 CPU worker and the daily ECDLP-80 CUDA walk added
two more accepted proofs. ECDLP-96 was still running and BN-96 was queued when
this snapshot was captured. Neither has a completed solve in this record.

| Curve | Method | Native compute reported to site | Site midnight-to-arrival | Accepted proof |
| --- | --- | ---: | ---: | --- |
| ECDLP-36 | CUDA BSGS | 78 ms | 481 ms | [#3895](https://ecdlp.live/proof/3895) |
| SS-36 | CUDA BSGS | 63 ms | 278 ms | [#3909](https://ecdlp.live/proof/3909) |
| ECDLP-52 | CUDA BSGS | 63 ms | 267 ms | [#3908](https://ecdlp.live/proof/3908) |
| SS-52 | CUDA BSGS | 69 ms | 267 ms | [#3899](https://ecdlp.live/proof/3899) |
| ECDLP-64 | Prepared CUDA table | 166 ms | 533 ms | [#3907](https://ecdlp.live/proof/3907) |
| SS-68 | Prepared CUDA table | 99 ms | 285 ms | [#3896](https://ecdlp.live/proof/3896) |
| ECDLP-80 | CUDA rho | 541.883 s | 554.239 s | [#3926](https://ecdlp.live/proof/3926) |
| SS-128 | Certified field logs, preloaded CPU | 8.513 s | 8.920 s | [#3915](https://ecdlp.live/proof/3915) |

The saved [public overview](overview.json) credits `jgajek` with SS-128 first
blood at this snapshot. The SS-68 submission receipt also sets `isFirstBlood`,
but that standing is absent from the public overview, so it is not counted here.
None of these receipts claims an all-time record.

The site stores a self-reported native compute time; its separate site clock
includes beacon delivery, scheduling and submission. These are different
targets from the December 23 round, so their times are not paired performance
comparisons. Public-table preparation and certified SS-128 field-log work are
excluded from the compute column. ECDLP-80's long stochastic rho walk used
541.883 seconds before producing its proof.

The sprint and daily processes sometimes produced the same deterministic
signature with different local compute timers. For ECDLP-36, SS-36 and ECDLP-52,
the archived daily copy reports a different timer from the proof that the site
accepted. The table above uses the site's `computeMsSelfReported`, checked
against the [sprint proof and outcome files](sprint). The [manifest](manifest.json)
binds all eight submitted jobs to their [public verification bundles](published-bundles).
The v0.7.90 Windows CUDA release verifier and an independent Python ECDSA
implementation checked every saved proof. The audit also checks the signed
beacon, round, receipts, sprint backends and the public first-blood snapshot:

```powershell
python scripts/audit_daily_artifact.py --artifact docs/benchmarks/daily-2026-12-24 --binary PATH_TO_ECDLP
```

The [SS-128 preload log](ss128/ss-128-preload.stderr.log.gz) is compressed;
the ECDLP-80 walk log and full sprint outcomes are retained beside the proofs.
