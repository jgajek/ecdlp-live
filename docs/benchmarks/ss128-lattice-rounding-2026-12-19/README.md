# SS-128 exact lattice rounding and Gram reuse

The SS-128 smooth-lift target search builds an exact rank-four lattice for
each shift. The official v0.7.59 reducer spent about 100 aggregate CPU
seconds on these bases in one complete signed solve. We tested two exact
changes separately: first avoid large-integer division when a Gram–Schmidt
coefficient rounds to zero or one; then retain the fraction-free
Gram–Schmidt state through size reductions and successful Lovász steps,
rebuilding it only after a basis swap.

| Same signed December 19 SS-128 target | Official v0.7.59 | Exact rounding | Rounding + Gram reuse |
| --- | ---: | ---: | ---: |
| Complete post-preload target solve | 9.443 s | 9.114 s | 7.951 s |
| Quartic candidate trials | 1,458,771 | 1,466,419 | 1,462,515 |
| Trials / target-search second | 154,482 | 160,897 | 183,941 (+19.07% vs release) |
| Aggregated lattice-basis CPU time | 100.530 s | 96.666 s | 76.936 s |
| Lattice-basis CPU time / completed family | 1.103 ms | 1.055 ms | 0.842 ms (-23.67% vs release) |
| Fresh-process wall time, including certified log replay | 125.210 s | 124.424 s | 123.962 s |

All three were complete solves of the same original signed target on the RTX
4090 workstation's i9-14900K, using 16 workers pinned to logical CPUs
`0x0000ffff`. Each used beacon round `34945012`, certified field logs
`59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`,
and a fresh copy of the generator-only descent forest. The
[baseline](baseline/proof.json), [rounding](rounding/proof.json), and
[Gram-reuse](reuse/proof.json) proofs have matching beacon, public key,
message, and recovered signature. Their respective proof SHA-256 hashes are
`aaaa72b5ceee1e222abec4b37578bb722481cf9922d88b78ae19e15184380b38`,
`d0d02451e676342b872eadfd3c2797f0dba80963b3c78c9510318e36348a32cf`,
and `d069219b407e0f1ea176a275c389f635a9b80ea068473ee48206643f96a2498e`.
The paired stdout and stderr logs are archived in each proof directory.

A second signed target from December 18 used the same machine, affinity,
field logs, and fresh generator-only forest. Its beacon round was `34916212`.
This shorter target adds a separate complete-solve comparison:

| Same signed December 18 SS-128 target | Official v0.7.59 | Rounding + Gram reuse |
| --- | ---: | ---: |
| Complete post-preload target solve | 1.456 s | 1.425 s |
| Quartic candidate trials | 83,875 | 91,811 |
| Trials / target-search second | 57,606 | 64,429 (+11.84%) |
| Lattice-basis CPU time / completed family | 1.074 ms | 0.807 ms (-24.84%) |
| Fresh-process wall time, including certified log replay | 117.004 s | 116.541 s |

The [December 18 control](dec18-baseline/proof.json) and
[candidate](dec18-reuse/proof.json) proofs have matching signed targets and
solutions. Their proof SHA-256 hashes are
`973e68cd5a2ae4f91c69d3c31bf83dc63e839e63c159eaf5621d230bc9fe57aa`
and `ff669682399f6c5fcb4ae5c302f9d15a9b0a46d678d38dad25df818632be8f3d`.
Their stdout and stderr logs are archived beside the proofs. The shorter
search spends a larger fraction of its time on fixed startup work, so its
wall-time gain is smaller than its trial-rate gain.

The official release executable SHA-256 was
`41b7ac42ec6de226472e5324af8529432df52ef55b90860f868d586f02fa1300`.
The exact-rounding candidate was
`908a8a71cb206f1f0491ee8bc16d5265a71cb34acac81b7cc63f24cb8e7ccd50`,
and the Gram-reuse candidate was
`70e8715c31c8d455e56ec9d8f73ea25a281e00571321cef63ae8d193fff18509`.
The [December 19 runner](../ss128-binary-gcd-2026-12-19/run-profile.ps1)
and [December 18 runner](run-dec18-profile.ps1) check the signed inputs and
binary hashes before each fresh run. The [CI archive
audit](../../../scripts/audit_ss128_lattice_rounding_2026_12_19.py) checks
proof hashes, matching targets, phase telemetry, and native plus independent
ECDSA verification. In test builds, every reused Gram–Schmidt state is
compared with a fresh exact reconstruction on each LLL pass; the real-curve
lattice test exercises all supported SS widths.

These two same-target comparisons support the measured improvement but do
not establish a future solve-time distribution. Field-log construction
is excluded. The fresh-process wall figures include loading and replaying
the already-certified logs. Aggregated CPU phase times sum over workers and
are not wall times.
