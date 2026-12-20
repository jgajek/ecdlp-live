# ECDLP-80 CPU unbalanced-limb multiplication

The Windows 11 i9-14900K workstation completed a fresh 24-thread
`word-seeded-negation` solve of the original signed December 17 ECDLP-80
target. The candidate replaces two half-width multiplication limbs with a
64-bit low limb and a 16-bit high limb for 80-bit fields; the analogous 96-bit
path uses a 32-bit high limb. The RTX 4090 searched BN-96 concurrently. This
repeat proof was not submitted because the same handle and daily target had
already been accepted.

| Complete signed solve | Wall time | Operations | Operations per wall second |
| --- | ---: | ---: | ---: |
| Unbalanced-limb candidate | 6,937.097 s | 1,338,706,223,614 | 192.978 M/s |

The tagged v0.7.65 control is still solving this same target. Its complete
proof and proof-normalized rate are required before drawing a matched speed
conclusion. The candidate's shorter or longer collision path alone cannot
establish a throughput change.

The [proof](proof.json) passed the native verifier and an [independent
curve/ECDSA audit](../../../scripts/audit_cpu80_unbalanced_2026_12_20.py).
The [process record](results.json) and raw [solver log](solve.stderr.log)
bind the target, binary and elapsed time. Candidate source commit
`4b3e402` was cherry-picked as `d346993`; the source archive SHA-256 is
`CB5C8E1357EE49DC0C6B1ED9A5ED14691F5B221109985236879981A880BC2B1A`,
and the candidate executable SHA-256 is
`91AB82498D9C403519688E16F8157A83FCA984BBC59FB6F3371D62FAECEDB5FB`.
Repeat the audit with `python scripts/audit_cpu80_unbalanced_2026_12_20.py
--binary PATH_TO_TRUSTED_ECDLP`; optional `--candidate-binary` and `--source`
arguments check those exact artifacts.
