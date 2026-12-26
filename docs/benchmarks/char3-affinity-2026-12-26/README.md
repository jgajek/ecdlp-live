# Characteristic-three CPU affinity, complete signed solves

The i9-14900K / RTX 4090 workstation repeated both original December 26
signed Char3 targets with the pinned v0.7.94 native QPA binary and public
factor bases. Each row contains **two complete verified curve solves**,
started concurrently. The RTX 4090 continued building the separate ECDLP-96
public table. These historical proofs were not resubmitted.

| Layout | Char3-97 compute | Char3-163 compute |
| --- | ---: | ---: |
| Both unpinned, control A | 5.560 s | 16.563 s |
| Char3-97 pinned to logical CPUs 0–15, trial A | 4.422 s | 17.797 s |
| Same, trial B | 4.373 s | 18.684 s |
| Same, trial C | 4.405 s | 17.779 s |
| Both unpinned, control B | 5.641 s | 16.818 s |

Pinning only Char3-97 improved its median by 21.3% on this signed target,
but slowed Char3-163's median by 6.6%. The latter curve is the stronger
all-time-record opportunity, so the staged 16+16-thread parallel sprint
remained unpinned during this comparison. These are same-target measurements, not a distribution of
future solve times; no site arrival time was measured for the offline runs.

The ten [raw proofs](.) bind the same official beacon, public keys, messages
and signatures as the two [accepted live proofs](../char3-parallel-2026-12-26/README.md).
[`audit.py`](audit.py) pins every proof byte, checks those identities and
Gunnar Evermann's credited QPA engine marker, and runs the native verifier:

```powershell
python docs/benchmarks/char3-affinity-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The [signed trial harness](run.ps1) set process affinity immediately after launch,
before each solver finished loading its public logs. Both proof timers start
after that preload. The binary SHA-256 is
`27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343`.
The Char3-97 factor base and generator log hashes are
`ed97512128662e2a21be415962243d91def810dfd3dedd5edffcb31859f222c4` and
`c34e7940ba73296edd81efaf9aba0e2677e6aa606b8e5fe035f1998cfe836d82`.
The Char3-163 pair is
`3773fa41033053e55fb49a99b02a72c02aac42cd9db690525254f1a145886506` and
`2dc94ce67dab9016aec1ef42a985c2b5a6e163bfbd2d45a2f8cbb51a05af1605`.
The QPA backend retains [Gunnar Evermann's contribution and license](../../../third_party/gevermann/README.md).
