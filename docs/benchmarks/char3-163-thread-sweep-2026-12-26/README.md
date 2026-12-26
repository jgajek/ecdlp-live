# Char3-163 thread allocation, December 26 UTC

Nine complete native CPU solves used the same original signed Char3-163 target
as [accepted proof #4026](https://ecdlp.live/proof/4026). The i9-14900K / RTX
4090 workstation ran published v0.7.94 (SHA-256
`27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343`)
with the same reusable public factor base and generator logs. An ECDLP-96 CUDA
public-table build continued during these CPU solves. The historical target
was never resubmitted.

| CPU threads | Three proof compute times | Median | Three process wall times |
| ---: | --- | ---: | --- |
| 16 | 16.230, 15.063, 17.608 s | 16.230 s | 16.427, 15.244, 17.795 s |
| 24 | 13.978, 15.163, 14.237 s | 14.237 s | 14.173, 15.350, 14.418 s |
| 32 | 13.431, 13.210, 15.089 s | 13.431 s | 13.627, 13.389, 15.269 s |

Run order alternated 16, 24, and 32 threads, with each setting used three
times. All nine proofs carry the official beacon, public key, canonical
message, and signature from proof #4026. Each passes the native verifier.
The separate [Char3-163](rehearsal-char3-163.json) and
[Char3-97](rehearsal-char3-97.json) runner rehearsals also carry the official
target identities and pass verification. Their hashes are pinned in
[`audit.py`](audit.py); they completed in 15.158 s and 3.644 s, respectively.
The 32-thread median is 17.2% shorter than the 16-thread median on this one
target. The next target may differ, and these offline runs do not measure site
arrival or guarantee a record. Starting Char3-163 first also gives it a chance
to arrive without waiting for Char3-97's proof and submission.

[`raw-results.json`](raw-results.json) is the original workstation output;
[`results.json`](results.json) adds proof paths and benchmark identity for the
repository's general evidence check. Each contains the exact timings and proof
hashes. [`run.ps1`](run.ps1) is the workstation harness. To check every
archived proof:

```powershell
python docs/benchmarks/char3-163-thread-sweep-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The native QPA backend includes [Gunnar Evermann's contributed code and
license](../../../third_party/gevermann/README.md).
