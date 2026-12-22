# SS-128 reduced real-coordinate projection

The [first real-coordinate projection candidate](../ss128-real-projection-2026-12-22/README.md) was slower than the published v0.7.81 solver on three signed targets. This [second patch](candidate.patch) keeps the same exact lattice constraint but skips field-coordinate reductions for canonical inputs, reuses the first coefficient directly, and uses conditional subtraction for an already reduced result. Noncanonical norm-one inputs still take the exact fallback. The coefficient oracle passed SS-128, SS-192 and SS-512; all 375 release-mode tests and strict Clippy passed.

The [runner](run.ps1) compared this candidate with the exact published v0.7.81 Windows CPU executable on the same three original signed targets, again alternating order. Every case used 16 P-core logical workers (`0x0000ffff`), certified field logs with context SHA-256 `59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`, and a fresh copy of the same generator-only [forest](forest.zip) (forest SHA-256 `4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f`). The BN-96 CUDA solve was active at the start of all six cases; ECDLP-96 had finished earlier.

| Signed UTC target and order | v0.7.81 trials/s | Candidate trials/s | Trial-rate change | v0.7.81 basis ns/trial | Candidate basis ns/trial |
| --- | ---: | ---: | ---: | ---: | ---: |
| December 20, control then candidate | 280,343 | 276,684 | **−1.305%** | 33,805 | 34,687 |
| December 21, candidate then control | 278,361 | 278,222 | **−0.050%** | 34,165 | 34,172 |
| December 22, control then candidate | 278,433 | 281,583 | **+1.132%** | 34,368 | 33,985 |

The [independent audit](audit.py) checks all six original signed proofs, ECDSA signatures, binary and proof hashes, identical target identities, telemetry and the rates above. It can also run the native verifier:

```powershell
python docs/benchmarks/ss128-reduced-projection-2026-12-22/audit.py --binary target/release/ecdlp.exe
```

Published control executable SHA-256: `248f063a6328e1de84ead1b15b8afac9decccea4eb14f7c98f69c7a9c70ea7bd`. Candidate executable SHA-256: `fdedc2efc73635a445bf9297ab5cf325515c200b8e5507dd00e9f7102945e37b`. This sample does not demonstrate a repeatable speedup, so the published v0.7.81 lattice path remains the default. These are retrospective signed solves and were not resubmitted.
