# Char3-163 signed prearm thread sweep, December 24, 2026

Five **complete solves of the same original signed December 24 Char3-163
target** ran on the Windows 11 RTX 4090 workstation. QPA used the i9-14900K
CPU while the scheduled P96 CUDA public-table preparation continued. The
local candidate binary came from commit `5dbceccf` with `cuda,char3-qpa`; its
SHA-256 is
`903805592cb030c966cd1e1b027dd11d800cdc37bf3ade56c28439a906c68079`.
It used the previously verified public factor base with SHA-256
`3773fa41033053e55fb49a99b02a72c02aac42cd9db690525254f1a145886506`.
The generator log was already cached. Public preparation time is excluded.

Each run used `solve --preload-field-logs --date 2026-12-24 --beacon` with an
archived signed beacon. That exercises table preload, proof locking, target
descent, original-curve scalar verification, and proof creation. The released
v0.7.93 verifier accepts all five saved proofs, which have the same target and
signature as [accepted proof #3936](https://ecdlp.live/proof/3936).

| CPU threads | Signed proof compute | Whole local command | Proof |
| ---: | ---: | ---: | --- |
| 12 | 15.065 s | 15.308 s | [proof](char3-163-prearmed-2026-12-24.json) |
| 16 | **13.207 s** | **13.375 s** | [proof](char3-163-prearmed-t16.json) |
| 20 | 13.772 s | 13.938 s | [proof](char3-163-prearmed-t20.json) |
| 24 | 13.210 s | 13.377 s | [proof](char3-163-prearmed-t24.json) |
| 32 | 13.368 s | 13.531 s | [proof](char3-163-prearmed-t32.json) |

The byte hashes, signed proof compute fields, and local command timings are in
[results.json](results.json). Sixteen and 24 threads differ by only 3 ms in
this one sweep; 16 is the lower-contention choice for a live prearm. These
historical runs used a local archived beacon and made **no site submission**.
Their times do not include midnight beacon delivery or network submission and
do not demonstrate an all-time record.
