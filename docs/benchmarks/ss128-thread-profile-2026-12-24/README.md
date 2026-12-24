# SS-128 signed CPU thread and phase diagnostic, December 24 UTC

The RTX 4090 workstation's i9-14900K replayed the original signed December
24 SS-128 target with the official v0.7.90 executable (SHA-256
`070ca4fac65cce73c425fb226edb742a5c8d3e74a30a1bae1eed41f77167bc86`).
Both runs used the same certified field-log record and an isolated copy of the
daily descent forest.
The already recovered target field-log result was removed **from each copy**
before its run; the daily forest was unchanged. Each run loaded and certified
the public precomputation before reading the saved signed beacon, then searched,
signed, and verified a complete proof. These retrospective proofs were not
submitted again.

| CPU workers | Affinity | Post-preload signed proof | Target trials | Trials per proof second |
| --- | --- | ---: | ---: | ---: |
| 16 | Logical CPUs 0–15 | 8.475 s | 2,298,138 | 271,167 |
| 32 | All 32 logical CPUs | 4.172 s | 1,159,322 | 277,881 |

The trials differ because the worker count changes the candidate families and
the point at which a valid lift appears. This one target does **not** establish
that 32 workers double throughput; trials per proof second are similar. Keep
the daily 16-worker setting until a multi-target, order-balanced signed
comparison shows a reliable gain.

The opt-in profiles sum time across workers, so their nanoseconds are **not**
wall-clock seconds. The 16-worker run attributed 79.374 worker-seconds to
lattice-basis construction and 50.652 to cofactor screening; the 32-worker run
attributed 68.143 and 55.718. Product modular arithmetic accounted for
32.912 and 40.162 worker-seconds within screening. Basis construction and
cofactor products are the next optimization targets. Profile collection was
enabled in both runs, so their timers should not be compared directly with the
unprofiled [8.513-second submitted proof](../daily-2026-12-24/README.md).

The [16-thread proof](proof16.json), [32-thread proof](proof32.json), and their
[16-thread](stderr16.log) and [32-thread](stderr32.log) traces retain exact
workstation bytes. Both proofs have the accepted proof's beacon, public key,
message, and signature. The official binary's `verify` command and independent
Python curve/subgroup/ECDSA arithmetic passed. Recheck the archived evidence:

```powershell
python scripts/audit_ss128_thread_profile.py --binary target/release/ecdlp.exe
```
