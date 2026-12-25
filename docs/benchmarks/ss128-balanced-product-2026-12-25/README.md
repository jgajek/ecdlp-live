# SS-128 balanced cofactor products on the workstation CPU

Six original signed December 19–24, 2026 UTC SS-128 targets were solved twice
on the Windows 11 x64 i9-14900K / RTX 4090 workstation. For the first four
release-control pairs, the baseline was the
[published v0.7.96 Windows CPU executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.96)
(SHA-256 `9D5D6845432F7DA4DA26A829012A812F46D786FDED71F61724948265121A28D1`).
The candidate was the same source and release build features with one opt-in
change: multiply each batch of distinct quartic candidate norms as a balanced
tree instead of a growing left-to-right product (SHA-256
`DB257DA544528F404A0393A5092B101AF39F1EFEB94502EF0F1669642724F041`).
Both variants retained exact cofactor, valuation and field-power checks.

Each arm used 16 logical CPUs (affinity `0x0000ffff`), the same certified public
logs (SHA-256 `59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`),
a fresh copy of the generator-only descent forest, and the same saved signed
beacon. The December 24 and 22 pairs ran baseline first; December 23 and 21
ran candidate first. The ECDLP-96 CUDA search shared the machine. Public log
construction and site submission are excluded; each proof's `compute_ms`
starts after preloading and beacon verification. Fresh-process wall time
includes roughly two minutes of certified-log replay per arm and is not the
rate denominator.

| Signed target | Baseline proof compute | Candidate proof compute | Baseline trials/s | Candidate trials/s | Rate change |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Dec 21](dec21/summary.json) | 8.828 s | 8.670 s | 353,945 | 358,785 | +1.37% |
| [Dec 22](dec22/summary.json) | 5.469 s | 5.038 s | 345,827 | 361,352 | +4.49% |
| [Dec 23](dec23/summary.json) | 3.197 s | 3.112 s | 343,306 | 355,819 | +3.64% |
| [Dec 24](dec24/summary.json) | 7.120 s | 7.201 s | 349,037 | 355,692 | +1.91% |
| **Aggregate** | **24.614 s** | **24.021 s** | **349,340** | **358,012** | **+2.48%** |

Trial counts vary slightly between parallel runs, so a faster trial rate does
not guarantee a faster solve on each target. The candidate won three of four
individual proof compute times.

Two further signed targets compared **the same candidate executable in both
arms**, changing only `ECDLP_QUARTIC_BALANCED_NORM_PRODUCT=0` for the sequential
baseline versus `1` for the balanced candidate. December 20 ran baseline first;
December 19 reversed the order. This isolates the product switch from binary
build differences. The candidate won both proof compute times.

| Same-binary signed target | Sequential proof compute | Balanced proof compute | Sequential trials/s | Balanced trials/s | Rate change |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Dec 19](dec19/summary.json) | 10.246 s | 10.085 s | 358,290 | 363,058 | +1.33% |
| [Dec 20](dec20/summary.json) | 13.724 s | 13.507 s | 355,911 | 360,847 | +1.39% |
| **Aggregate** | **23.970 s** | **23.592 s** | **356,928** | **361,792** | **+1.36%** |

All twelve saved proofs passed the native verifier and an independent
curve/subgroup/ECDSA audit; each pair yielded the same target signature. These
are retrospective solves and were not resubmitted. The [release-control run
script](run-pair.ps1), [same-binary switch script](run-optout-pair.ps1),
[byte-hash manifest](manifest.json), per-arm stdout/stderr logs and proofs
preserve the exact evidence. Recheck them with
`python scripts/audit_ss128_balanced_product_2026_12_25.py --binary path/to/ecdlp.exe`.

The candidate's measured path is now the source default. Set
`ECDLP_QUARTIC_BALANCED_NORM_PRODUCT=0` before starting the process to retain
the previous sequential product if a different certified-log geometry needs
investigation. This change affects CPU quartic cofactor screening only; it
does not alter saved public logs, the descent forest format or CUDA search.
