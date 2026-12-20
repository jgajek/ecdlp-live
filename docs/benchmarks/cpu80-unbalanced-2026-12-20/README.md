# ECDLP-80 CPU unbalanced-limb multiplication

The Windows 11 i9-14900K workstation completed two fresh, sequential 24-thread
`word-seeded-negation` solves of the same original signed December 17 ECDLP-80
target. The candidate replaces two half-width multiplication limbs with a
64-bit low limb and a 16-bit high limb for 80-bit fields; the analogous 96-bit
path uses a 32-bit high limb. The RTX 4090 searched BN-96 concurrently with
both runs. These repeat proofs were not submitted because the same handle and
daily target had already been accepted.

| Complete signed solve | Wall time | Operations | Operations per wall second |
| --- | ---: | ---: | ---: |
| Tagged v0.7.65 control | 8,793.469 s | 1,530,033,462,459 | 173.997 M/s |
| Unbalanced-limb candidate | 6,937.097 s | 1,338,706,223,614 | 192.978 M/s |

The candidate delivered **10.909% more proof-normalized operations per wall
second** than the released control on this matched signed target. The random
walks found collisions after different operation counts, so their wall times
alone do not measure the arithmetic change. This is one target and one
sequential pair; it does not establish an expected solve-time improvement.

Both [candidate](proof.json) and [control](control/proof.json) proofs passed the
native verifier and an [independent curve/ECDSA audit](../../../scripts/audit_cpu80_unbalanced_2026_12_20.py).
Their [candidate](results.json) and [control](control/results.json) process
records and raw logs bind the target, binaries and elapsed times. The
[pinned control launcher](control/control-after-candidate.ps1) and its
[watcher record](control/control-watcher.log) establish that the fresh control
started only after the candidate finished. Candidate source commit
`4b3e402` was cherry-picked as `d346993`; the source archive SHA-256 is
`CB5C8E1357EE49DC0C6B1ED9A5ED14691F5B221109985236879981A880BC2B1A`,
and the candidate executable SHA-256 is
`91AB82498D9C403519688E16F8157A83FCA984BBC59FB6F3371D62FAECEDB5FB`.
The released control executable SHA-256 is
`9CF9278DFB19D829A06E05EA3149C910E1A12A267E53B2CFEBC278B7A9EA180D`.
Repeat the audit with `python scripts/audit_cpu80_unbalanced_2026_12_20.py
--binary PATH_TO_TRUSTED_ECDLP`; optional `--candidate-binary`,
`--control-binary` and `--source` arguments check those exact artifacts.
