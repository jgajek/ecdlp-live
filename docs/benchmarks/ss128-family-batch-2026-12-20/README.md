# SS-128: batching adjacent quartic families

The RTX 4090 workstation's i9-14900K completed two solves of the **same original signed December 20 UTC SS-128 target** with the opt-in family-batching branch `d9f7dc0`. Both used 16 workers pinned to logical CPUs 0–15, the same certified field logs and the same signed beacon. The only changed runtime setting was `ECDLP_QUARTIC_BATCH_FAMILIES=1` versus `4`. Each run used its own descent forest; neither reused another run's discovered target relations. Public field-log construction predates both runs and is excluded from the proof timer.

| Batch families | Proof `compute_ms` | Target trials | Trials/s | Aggregate cofactor CPU time |
| ---: | ---: | ---: | ---: | ---: |
| [1](batch1-p16/proof.json) | 14.663 s | 3,076,023 | 209,781 | 58.925 s |
| [4](batch4-p16/proof.json) | 16.092 s | 3,094,903 | 192,326 | 82.521 s |

The four-family variant delivered **8.32% fewer trials per second** and spent **40.05% more aggregate CPU time** in cofactor work. Its full process interval was 134.978 s versus 133.169 s for one family. This single same-target pair does not justify changing the released one-family default. In particular, combining more norms raised the costs of product reduction, GCD and per-norm stripping instead of amortizing them.

The [one-family](batch1-p16/result.json) and [four-family](batch4-p16/result.json) manifests bind the archived proofs to SHA-256 digests. Both proofs passed `ecdlp verify` on the workstation and again after archive copy. Their signed beacon, public key, message and signature match the previously accepted December 20 [SS-128 proof](../daily-2026-12-20/ss-128/ss-128-34973812-jgajek.json); no duplicate submission was made. The [one-family](batch1-p16/solve.stderr.log) and [four-family](batch4-p16/solve.stderr.log) logs contain aggregate phase counters. The proof hashes match their manifests.
