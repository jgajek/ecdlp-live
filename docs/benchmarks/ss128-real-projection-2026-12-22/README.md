# SS-128 real-coordinate Frobenius projection

The rank-four lattice needs one nonzero coordinate of each Frobenius constraint. The [candidate patch](candidate.patch) computes the real coordinate directly, falling back to complete Fp² products only when all four real coefficients vanish. It retains the norm-one check, exact lattice reduction and final field-log verification. The complete-product coefficient oracle passed SS-128, SS-192 and SS-512 tests; all 375 release-mode tests and strict Clippy passed.

The [runner](run.ps1) compared that candidate with the exact published v0.7.81 Windows CPU executable on three original signed targets, alternating run order. Every case used 16 P-core logical workers (`0x0000ffff`), certified field logs with context SHA-256 `59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`, and a fresh copy of the same generator-only [forest](forest.zip) (forest SHA-256 `4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f`). ECDLP-96 had finished before these cases; the BN-96 CUDA child started at 20:34:29 UTC and remained live after the six CPU runs at 20:37–20:50 UTC.

| Signed UTC target and order | v0.7.81 trials/s | Candidate trials/s | Trial-rate change | v0.7.81 basis ns/trial | Candidate basis ns/trial |
| --- | ---: | ---: | ---: | ---: | ---: |
| December 20, control then candidate | 280,185 | 278,108 | **−0.741%** | 33,857 | 34,396 |
| December 21, candidate then control | 278,659 | 276,250 | **−0.864%** | 34,185 | 34,862 |
| December 22, control then candidate | 280,885 | 278,131 | **−0.981%** | 33,850 | 34,614 |

The [independent audit](audit.py) checks all six original signed proofs, ECDSA signatures, binary and proof hashes, identical target identities, telemetry and the rates above. It can also run the native verifier:

```powershell
python docs/benchmarks/ss128-real-projection-2026-12-22/audit.py --binary target/release/ecdlp.exe
```

Published control executable SHA-256: `248f063a6328e1de84ead1b15b8afac9decccea4eb14f7c98f69c7a9c70ea7bd`. Candidate executable SHA-256: `6dd5227bd2c33dda40a046f192a35b9a744fa04fb665ac26e626013eb751c973`. The complete solves show a consistent small regression, so this first projection implementation is not the new default. A subsequent candidate removes avoidable reductions from the projection itself. These are retrospective signed solves and were not resubmitted.
