# SS-128 batched cofactor GCD, signed-target comparison

On the RTX 4090 workstation's i9-14900K, the quartic smooth-lift search
screened 16 candidate norms together. Its cofactor phase spent nearly half
its CPU time in one GCD between a roughly 1,911-bit combined norm and a
remainder of the large factor-base prime product. Replacing that one
Euclidean division-based GCD with a binary shift/subtract GCD was tested on
the original signed December 19, 2026 SS-128 target.

| Same signed target | v0.7.57 + cofactor profile | Binary GCD candidate |
| --- | ---: | ---: |
| Post-preload complete solve | 11.198 s | 9.572 s |
| Quartic candidate trials | 1,456,931 | 1,441,763 |
| Trials / post-preload second | 130,106 | 150,623 (+15.77%) |
| Aggregated batch GCD time | 27.990 s | 4.416 s |
| Aggregated cofactor time | 59.505 s | 36.656 s |
| Fresh-process wall time, including certified log replay | 126.678 s | 125.301 s |

These are complete signed solves, rather than synthetic operation-rate
measurements. Both runs used 16 workers with logical CPU affinity
`0x0000ffff`, the same verified signed beacon (round 34945012), the same
certified field logs (`59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`),
and fresh copies of a generator-only descent forest. The first run's archived
proof and phase log are in the [cofactor profile](../ss128-cofactor-profile-2026-12-19/).
This candidate's [proof](proof.json), [stdout](stdout.log), and
[stderr](stderr.log) are archived here. The proof SHA-256 is
`a8ceca8713b70b9a1ab09e45d2594706718b2d8c8cc95559518e2cd4eb3f51d5`.
The candidate binary SHA-256 is
`0b650f0bc94a752d38afba79bc5aea4c42517fad42eba1275b879d4339cb5455`.
The [run script](run-profile.ps1) checks the binary and signed inputs before
launching and refuses an existing output directory.

The native proof verifier and `scripts/audit_ecdsa.py` independently accepted
the candidate proof. A focused test compares binary and Euclidean GCD on
zero, unit, equal, shifted, and deterministic large random inputs. Another
test compares the batched cofactors to independent trial division. A single
same-target pair gives encouraging evidence, but does not establish the
future solve-time distribution. Field-log construction is excluded from both
solve times; the fresh-process wall figures include loading and replaying
the already-certified logs.
