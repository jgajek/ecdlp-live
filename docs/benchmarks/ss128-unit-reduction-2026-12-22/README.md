# SS-128 unit-quotient lattice reduction trial

The [candidate patch](candidate.patch) replaces full `BigInt` multiplications with exact additions or subtractions when an LLL size-reduction quotient is `+1` or `-1`. Every other quotient follows the released path. The patch applies to `b8b91f5c62d1334da7bde7f099cacf91af80fe92` and produced Windows CPU executable SHA-256 `36EA93FE66BF7E6DF5D88821A0CB46EF0A29188EE410B0BB66F4089F39D94A90`. The published v0.7.77 baseline SHA-256 is `D48F80797269CDEA66FD65F7DD0D5C3D29C62F3C29198120E9237C4FDFCDED95`.

Both executables completed four matched original signed SS-128 targets on the Windows 11 i9-14900K/RTX 4090 workstation. The [first runner](run.ps1) used baseline/candidate order on December 20 and the reverse on December 21; the [second runner](run-extra.ps1) used those orders on December 18 and 22. Each case copied the same generator-only forest (SHA-256 `4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f`), reused certified field logs, and pinned 16 workers to P-core logical CPUs `0x0000ffff`. ECDLP-96 was using the GPU. Public precomputation and runtime preload preceded the proof timer.

| Signed UTC target | Baseline trials/s | Candidate trials/s | Change | Baseline/candidate basis ns per trial |
| --- | ---: | ---: | ---: | ---: |
| December 18 | 195,210 | 199,831 | +2.37% | 41,154 / 41,200 |
| December 20 | 236,296 | 241,272 | +2.11% | 44,267 / 43,233 |
| December 21 | 240,120 | 239,923 | −0.08% | 43,323 / 43,542 |
| December 22 | 239,365 | 240,576 | +0.51% | 43,778 / 43,619 |

December 18 searched for under half a second, so its rate is startup-sensitive. The three longer targets show a mixed basis-cost result and only one throughput gain above 1%. **Keep the released reducer.** These trials do not establish a reliable speedup. Different collision lengths also make individual proof times unsuitable for ranking expected solve time.

Each date and variant directory contains its full [signed proof](2026-12-22/candidate/proof.json), result with the pinned proof hash, and raw phase log. All eight proof hashes matched, passed the native v0.7.77 verifier during the run, and passed `python scripts/audit_ecdsa.py PROOF` independently after transfer. Within each date, the two proofs have identical signed beacon, derived public key, message and signature. The candidate's release-mode exact lattice tests passed, including independent rational rounding and reduced-basis checks across supported SS widths. `git apply --check` confirms the archived patch applies cleanly after restoring the released source. Retrospective proofs were not resubmitted.
