# RTX 4090 co-resident CUDA sprint memory

The published v0.7.64 CUDA build (SHA-256 `0bcd2279925c5a9b315a260194b28e60d4653e5306a73e06f4f88339ceef50d7`) simultaneously armed three separate `record-sprint` processes: four small-curve BSGS tables with 26-bit baby tables, an ECDLP-64 2²⁹-endpoint verified public cache, and an SS-68 verified public cache. The ongoing BN-96 CUDA solve remained active. Each process logged successful public preparation and stayed alive for the GPU-memory snapshot; the bounded [rehearsal script](../../../scripts/rehearse-cuda-sprint-memory.ps1) then stopped all three before any new signed round. No proof or submission was made by this operational check.

| SS-68 public table | GPU memory used | GPU memory free |
| --- | ---: | ---: |
| 2²⁸ endpoints, 6 GiB | 23,808 MiB | 335 MiB |
| 2²⁷ endpoints, 3 GiB | 20,736 MiB | 3,407 MiB |

The smaller SS-68 table restored exactly 3,072 MiB of measured headroom. Both configurations fit in this snapshot, but 335 MiB is too narrow a margin for the live sprint. The 3,407 MiB result supports using the 2²⁷ SS-68 table alongside the larger ECDLP-64 table on this workstation. This is a co-residency check, not a curve-solve benchmark or a guarantee against unrelated GPU users. The [2²⁸ metadata and logs](ss68-bits28/meta.json) and [2²⁷ metadata and logs](ss68-bits27/meta.json) retain the time, binary hash, cache-load messages and preparation markers.

The exact [December 21 UTC launcher](dec21-launch.ps1), SHA-256 `15e7060f3dcaa8a946533cccf1751954b3428554c7d63c2d904434aea476378c5`, passed its no-action resource validation and is registered on the workstation for **December 20 at 23:55 UTC**. It uses the published v0.7.64 executable, the verified 2²⁹ ECDLP-64 and 2²⁷ SS-68 caches, and the 26-bit 52-curve baby tables. The task requires at least 22,000 MiB free before launch, then checks its clock, binary and caches and preserves verified sprint proofs in the daily runner's state. Its future result must be audited separately; this registration is not a claim of a December 21 solve or submission.
