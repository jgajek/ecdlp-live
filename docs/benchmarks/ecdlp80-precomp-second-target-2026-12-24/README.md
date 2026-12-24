# ECDLP-80: second signed rho versus public-table comparison

The released v0.7.85 Windows CUDA binary (SHA-256
`662373a2326d160f4871ac4d265fe9e029ffb6932246c2a2b46639cd447ea56e`)
reloaded the previously verified 75%-filled public ECDLP-80 table on the RTX
4090 workstation. It solved the **original signed December 24 target** for
round `35089012` in 195.739 seconds of proof-reported native compute
(195.748 seconds online in the [process result](solve.stdout.log)). The table
reload and setup took 33.176 seconds before the search. The retained
[prepared proof](prepared-proof.json) passed the v0.7.90 native verifier and an
independent Python curve/ECDSA audit. It has the same beacon, public key and
deterministic signature as the [accepted daily rho proof](../daily-2026-12-24/daily/ecdlp-80-35089012-jgajek.json),
[#3926](https://ecdlp.live/proof/3926), so it was not resubmitted.

| Signed target | Daily CUDA rho | Prepared CUDA online | Faster observed route |
| --- | ---: | ---: | --- |
| [December 23](../v85-precomp80-2026-12-23/README.md) | 40.369 s | 108.092 s | Rho |
| December 24 | 541.883 s | 195.739 s | Prepared table |

These are two different signed targets, each solved by both methods. Collision
lengths vary substantially; the result is insufficient to estimate the
expected-time distribution or establish a new daily default. The public table
needed 1,567.153 seconds to build once on December 23 and occupies 16 GiB;
the daily rho timers exclude that public work. Both December 24 searches shared
the GPU with an ECDLP-96 daily run at different times, so the pair is not a
controlled throughput measurement. The prepared route could be explored as a
bounded fallback after the six-curve midnight sprint, but its memory use and
effect on ECDLP-96 require a measured schedule before deployment.

The [audit script](../../../scripts/audit_ecdlp80_precomp_second_target.py)
checks the archived file hashes, verified cache reload, table geometry,
signed-target identity, public accepted proof, native verification and
independent ECDSA arithmetic:

```powershell
python scripts/audit_ecdlp80_precomp_second_target.py --binary PATH_TO_ECDLP
```
