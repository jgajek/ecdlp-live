# SS-128 CPU affinity on a complete signed target

The Windows 11 RTX 4090 workstation repeated the original signed December 19 SS-128 target (`drand` round `34945012`) with the same published v0.7.48 CPU executable, certified field logs, 16-worker daily baseline, and isolated generator-only forests. The baseline was the live solve accepted as [proof #3621](https://ecdlp.live/proof/3621). Two offline replays restricted their process affinity to logical processors 0–15 (`0x0000ffff`); neither was submitted again. The RTX 4090 continued its BN-96 search during all three CPU solves.

| Complete signed solve | Affinity | Workers | Native time including log replay | Target lift trials | Effective trials/s |
| --- | --- | ---: | ---: | ---: | ---: |
| [Live daily baseline](../daily-2026-12-19/ss-128/ss-128-34945012-jgajek.json) | Normal Windows scheduling | 16 | 413.008 s | 1,524,035 | 3,690 |
| [Pinned eight-worker proof](p8/proof.json) | `0x0000ffff` | 8 | 409.876 s | 1,461,267 | 3,565 |
| [Pinned 16-worker proof](p16/proof.json) | `0x0000ffff` | 16 | 369.320 s | 1,465,107 | 3,967 |

With the same worker count, the pinned run had **7.505% higher effective trial rate** and **10.578% lower complete time** than the live baseline on this target. Its trial count was 3.9% smaller, so the wall-time difference alone would exaggerate the throughput gain. Pinned eight-worker throughput was 3.386% below the 16-worker baseline; its slightly shorter wall time came from finding the answer after fewer trials. This single repeated target does not establish a future solve-time distribution or prove that the low 16 logical processors are the fastest affinity on every machine.

Both pinned runs used byte-identical copies of the same zero-node forest manifest (SHA-256 `4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f`) and only its certified generator answer (SHA-256 `23c5f097b18216d35b1c7938008ef51381aea3e05a92d869d524f5d84cc2f56b`). The manifest was last modified on December 15, before this target. Neither copy contained a target answer or shift progress. The field-log record digest was `59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`. The published Windows CPU executable SHA-256 was `06d6a3dcc15884fdf0f7ac54bfe130e749164ea4a7317c6e6ac2dcc5a9864366` for all runs. The original factor-base-log campaign is excluded; fresh certificate replay is included.

The [`p8`](p8/stderr.log) and [`p16`](p16/stderr.log) telemetry logs record the nonzero target trials. Each corresponding [`stdout`](p8/stdout.log) records the native complete timer. Every proof passed the released native verifier and the independent integer-arithmetic ECDSA audit. Run `python scripts/audit_ss128_affinity_2026_12_19.py --binary PATH_TO_ECDLP` from the repository root to replay the comparison and both checks. The two replays reproduce the published signature; they are not two new daily targets.
