# SS-128 reusable Frobenius powers

The rank-four Frobenius lattice uses the same powers `1, alpha, alpha², alpha³` for every target shift. The [candidate patch](candidate.patch) builds those powers and their conjugates once per parallel search instead of recomputing them for every family. The norm-one check on each target, exact LLL reduction and final field-log verification remain in place. [The runner](run.ps1) compares the candidate with the exact published v0.7.80 Windows CPU executable on three original signed targets, alternating run order.

Every run used 16 P-core logical workers (`0x0000ffff`), the same certified SS-128 field logs (context SHA-256 `59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`) and a fresh copy of the same generator-only [forest](forest.zip) (forest SHA-256 `4044073861bdadb0cc0e27d68515987592f7c63742f9ab6db396a4eed6beb96f`). The live ECDLP-96 CUDA search was active at the start of each case. The six individual forest snapshots were checked against the shared archive; they remain in the local experiment and are omitted from the repository as duplicates.

| Signed UTC target and order | Published trials/s | Candidate trials/s | Trial-rate change | Published basis ns/trial | Candidate basis ns/trial |
| --- | ---: | ---: | ---: | ---: | ---: |
| [December 20](2026-12-20/candidate/proof.json), control then candidate | 279,721 | 279,846 | **+0.045%** | 33,994 | 34,381 |
| [December 21](2026-12-21/candidate/proof.json), candidate then control | 276,770 | 281,526 | **+1.718%** | 34,523 | 33,854 |
| [December 22](2026-12-22/candidate/proof.json), control then candidate | 278,341 | 280,359 | **+0.725%** | 34,457 | 34,395 |

The [independent audit](audit.py) checks all six ECDSA signatures, exact binary and proof hashes, same-target identities, original telemetry and rates above. It also optionally runs the native verifier:

```powershell
python docs/benchmarks/ss128-precomputed-powers-2026-12-22/audit.py --binary target/release/ecdlp.exe
```

The published control executable SHA-256 is `3588b8dcf01937049ac45496642242b4f34e00a683b48a98021add70a3979416`; the candidate executable SHA-256 is `5ce15228c5f5bf3c1c06e8f12db344e1651fe77eb1c98ee0fc96646392e5814d`. All 374 release-mode tests and strict Clippy passed. These are complete signed solves, but the comparison excludes certified field-log construction and preload replay. Trial-rate changes are small and basis cost moves in both directions; the sample does not establish a reliable future solve-time gain. The code change is adopted because it removes four fixed-power Fp² products and four conjugations per family without affecting the search or verification rules. Historical proofs were not resubmitted.
