# SS-128 ternary-lift selection, December 17

The Windows 11 i9-14900K workstation compared the published v0.7.48 CPU solver with an experimental candidate that enumerates short ternary combinations of four lattice vectors and keeps the 16 lowest exact norms per shift. Both variants completed the **same two original signed SS-128 targets** with 16 CPU threads. Each process began with a separate generator-only forest, replayed the same certified field logs, searched without a cached target answer, and produced a proof. The BN-96 CUDA daily search continued in the background. Pair order was reversed between dates.

| Signed target | v0.7.48 wall | Ternary wall | v0.7.48 target compute | Ternary target compute | Target trials, baseline → ternary | Ternary trial-rate change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| December 17 | 200.886 s | 198.863 s | 39.874 s | 36.750 s | 233,905 → 215,857 | +0.129% |
| December 15 | 308.075 s | 549.831 s | 145.674 s | 387.661 s | 882,912 → 2,383,331 | +1.437% |

All four proofs reproduce the corresponding original signed public key, message and signature. Both workstation binaries verified every proof, and `python scripts/audit_ss128_ternary_2026_12_17.py --binary PATH_TO_CLIENT` rechecks the hashes, telemetry, original targets, curve arithmetic and ECDSA signature independently. The [raw results](audited-results.json), [guarded runner](run.ps1), [candidate source patch](candidate.patch), four proofs and process logs are archived here. The patch was applied to main commit `f3088f8` and built as executable SHA-256 `80ad88b50fbf76325c746f71a2b862124fb32e40dd08efdd6e92f66e5548fdf2`; the published v0.7.48 baseline executable was `06d6a3dcc15884fdf0f7ac54bfe130e749164ea4a7317c6e6ac2dcc5a9864366`. The repeated historical targets were not resubmitted.

The candidate's trial throughput changed little. Selecting different lifts shortened the first target but made the second search 2.66 times as long. **Keep the published v0.7.48 lift selection.** Two targets do not establish the expected future solve-time distribution. Each wall time includes fresh-process certificate replay; the earlier relation collection and field-log construction are excluded.
