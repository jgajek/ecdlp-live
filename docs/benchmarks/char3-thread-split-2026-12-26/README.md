# Characteristic-three concurrent CPU thread allocation

The i9-14900K / RTX 4090 workstation repeated both original December 26
signed Char3 targets using the pinned v0.7.94 native QPA binary and reusable
public factor bases. Each row started **both curves concurrently**, with no
process affinity. The RTX 4090 continued building the separate ECDLP-96 public
table. Every proof was checked by `ecdlp verify`; no historical proof was
resubmitted.

| Allocation (Char3-97 + Char3-163) | Char3-97 compute | Char3-163 compute |
| --- | ---: | ---: |
| 16 + 16, control A | 5.522 s | 16.346 s |
| 8 + 24, trial A | 15.262 s | 16.583 s |
| 8 + 24, trial B | 13.716 s | 16.547 s |
| 8 + 24, trial C | 13.021 s | 16.612 s |
| 16 + 16, control B | 5.808 s | 16.425 s |

The 8 + 24 split raised the Char3-97 median from 5.665 to 13.716 s and the
Char3-163 median from 16.386 to 16.583 s. It improves neither curve on this
target. That parallel configuration kept **16 + 16 unpinned** for its subsequent
rehearsal; the [later serial thread sweep](../char3-163-thread-sweep-2026-12-26/README.md)
selected 32 threads for Char3-163 first in the current sprint. This is a
same-target CPU comparison, not a forecast for future rounds; public
preparation, proof preload and site arrival are separate from these proof
compute timers.

The ten [raw proofs](.) match the official signed beacon, public keys,
messages and signatures in the two [accepted live proofs](../char3-parallel-2026-12-26/README.md).
[`audit.py`](audit.py) pins each proof byte, checks the target identity,
thread allocation and contributor marker, and invokes the native verifier:

```powershell
python docs/benchmarks/char3-thread-split-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The [non-submitting workstation harness](run.ps1) checks the exact executable
and public-table hashes before each series. Its binary SHA-256 is
`27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343`.
The Char3-97 factor-base and generator-log hashes are
`ed97512128662e2a21be415962243d91def810dfd3dedd5edffcb31859f222c4`
and `c34e7940ba73296edd81efaf9aba0e2677e6aa606b8e5fe035f1998cfe836d82`.
The Char3-163 pair is
`3773fa41033053e55fb49a99b02a72c02aac42cd9db690525254f1a145886506`
and `2dc94ce67dab9016aec1ef42a985c2b5a6e163bfbd2d45a2f8cbb51a05af1605`.
The native QPA backend retains [Gunnar Evermann's contribution and license](../../../third_party/gevermann/README.md).
