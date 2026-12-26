# Characteristic-three parallel prearm, December 26 UTC

Two original, signed daily targets were solved and submitted by the serial
workstation sprint: [char3-97 proof #4022](https://ecdlp.live/proof/4022) and
[char3-163 proof #4026](https://ecdlp.live/proof/4026). Both were daily first
blood. The official site clock starts at midnight UTC, so char3-163's site time
includes the earlier char3-97 solve and submission.

The same published v0.7.94 Windows executable (SHA-256
`27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343`)
then solved **both same signed targets concurrently** on the i9-14900K / RTX 4090
workstation. Public factor bases and generator logs were preloaded in each
process. The RTX 4090 was busy with separate ECDLP-96 public precomputation;
these are complete CPU curve solves, not kernel microbenchmarks. Rehearsal
proofs were saved locally and were not resubmitted.

| Configuration | Char3-97 proof compute | Char3-163 proof compute | Site arrival |
| --- | ---: | ---: | ---: |
| Live serial, 16 threads each, 97 first | 3.879 s | 18.421 s | 4.262 s / 23.700 s |
| Parallel 16+16, trial A | 5.760 s | 16.874 s | Offline; no submission |
| Parallel 16+16, trial B using the sprint runner | 5.719 s | 16.534 s | Offline; no submission |
| Parallel 8+16 using the sprint runner | 11.215 s | 16.289 s | Offline; no submission |

The 16+16 parallel layout gives char3-163 a chance to reach the site without
waiting for char3-97. It slowed char3-97 on this target, and two same-target
trials do not establish a future solve-time distribution. The 8+16 layout
slowed char3-97 much more. The 16+16 layout was staged as the next record
attempt. A subsequent [nine-proof serial thread sweep](../char3-163-thread-sweep-2026-12-26/README.md)
favored 32 threads for Char3-163, so the current live task instead runs
Char3-163 first at 32 threads and Char3-97 second at 16. Its first site
receipt will establish the fresh-target outcome.

All eight proof files in this directory bind the same official beacon and the
same per-curve public keys and signatures. The two live receipts and published
site bundles confirm acceptance and the site's independent `bigint-char3`
verification. [`audit.py`](audit.py) checks file hashes, site identities,
same-target proof equality, credited QPA engine metadata, and each complete
proof with the native verifier:

```powershell
python docs/benchmarks/char3-parallel-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The optional QPA backend retains [Gunnar Evermann's contribution and license](../../../third_party/gevermann/README.md).
