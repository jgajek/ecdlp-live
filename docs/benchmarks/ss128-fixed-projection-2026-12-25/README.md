# SS-128 fixed-width Frobenius projection

Seven same-binary A/B pairs solved six original, signed December 19–24, 2026
UTC SS-128 targets on the Windows 11 i9-14900K / RTX 4090 workstation. The
seventh pair replayed December 24 in reverse order. Both arms used the same
release-mode Windows executable (SHA-256
`04F65903994000380E183963C3887379B411BAF64D581D592AD8D1E900FFC0F4`),
16 logical CPUs pinned to affinity `0x0000ffff`, the same certified field
logs (SHA-256 `59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`),
and a fresh copy of the generator-only descent forest per arm. The ECDLP-96
CUDA search continued concurrently. None of these retrospective proofs was
resubmitted.

The sole runtime switch was `ECDLP_QUARTIC_FIXED_PROJECTION=0` for the
arbitrary-precision baseline or `1` for the candidate. For the 128-bit
quartic field, the candidate computes the norm-one check and the exact
Frobenius constraint with two-limb Montgomery arithmetic. It converts the
result back to arbitrary-precision integers before the unchanged inverse,
exact LLL reduction, norm screening, ideal-log replay, and final field-power
check. Wider fields and noncanonical inputs use the previous exact path.

| Signed target and order | Baseline compute | Candidate compute | Baseline trials/s | Candidate trials/s | Rate change |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Dec 24, baseline first](dec24-control-first/summary.json) | 7.346 s | 7.093 s | 350,991 | 361,773 | +3.072% |
| [Dec 23, candidate first](dec23-candidate-first/summary.json) | 3.091 s | 3.118 s | 350,498 | 352,030 | +0.437% |
| [Dec 22, baseline first](dec22-control-first/summary.json) | 5.152 s | 5.090 s | 356,058 | 356,371 | +0.088% |
| [Dec 21, candidate first](dec21-candidate-first/summary.json) | 8.620 s | 8.370 s | 360,703 | 361,862 | +0.321% |
| [Dec 20, baseline first](dec20-control-first/summary.json) | 13.581 s | 13.201 s | 357,853 | 361,266 | +0.954% |
| [Dec 19, candidate first](dec19-candidate-first/summary.json) | 10.077 s | 10.068 s | 360,687 | 361,490 | +0.223% |
| [Dec 24 replay, candidate first](dec24-candidate-first-replay/summary.json) | 7.187 s | 7.191 s | 356,424 | 359,057 | +0.739% |
| **Aggregate** | **55.054 s** | **54.131 s** | **357,135** | **360,181** | **+0.853%** |

The aggregate rate divides the sum of candidate trials by its summed solve
compute time, and likewise for the baseline. Parallel workers stop at slightly
different trial counts, so individual proof time need not move in the same
direction as the per-trial rate. Public log construction and roughly two
minutes of certified-log replay per process are excluded from the solve
compute timer; the summaries record fresh-process wall times separately.
The candidate won all seven rate pairs and five of seven proof compute times.

A separate [default-on smoke solve](default-smoke-dec24/proof.json) used the
final source configuration with the projection switch unset. Its executable
SHA-256 was `CE70A6C00B1ACE09DD224E05546DB27F265E7B46C61BA25C1D65B12A7668D9E9`.
It completed the same signed December 24 target in 7.259 s after 2,587,661
trials, produced the identical signature, and passed both proof verifiers.
This is a correctness check of the default setting, not an eighth matched
performance pair.

All 15 proofs passed the native verifier and an independent Python
curve/subgroup/ECDSA audit. Each pair produced the same signed target and
signature. The [runner](compare.ps1), [input-hash manifest](input-hashes.json),
[signed beacons](beacons), per-arm logs, summaries, and proof JSON files retain
the evidence. Recheck hashes, telemetry, both independent checks, and the
aggregate with:

```powershell
python scripts/audit_ss128_fixed_projection_2026_12_25.py --binary path/to/ecdlp.exe
```

Any current compatible binary can perform the native proof checks. If the
original comparison executable is available, add `--candidate-binary` with
its path to check its SHA-256 against the manifest as well.

This measured path is now the SS-128 default. Set
`ECDLP_QUARTIC_FIXED_PROJECTION=0` before process startup to retain the
previous arbitrary-precision projection if an unusual field-log setup needs
investigation. The change does not alter certified logs, descent-forest
formats, CUDA kernels, or the mathematical proof format.
