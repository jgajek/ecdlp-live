# Native solver algorithms

Every implemented solver runs inside the executable. No SageMath, WSL, CADO-NFS installation, or external solver process is used. This guide covers the current source, with older release-specific limits below.

The [December 2026 general ECDLP preprints](research/general-ecdlp-lhalf-2026-12-24.md) are reviewed separately. Their claimed asymptotic bounds have no demonstrated fixed-size advantage for the practical 80/96-bit challenges, so they are not implemented backends.

SS-128's prepared quartic descent retains 40 sorted exact lift candidates per
family and now sends their norms to the exact cofactor GCD in 16-norm groups.
The [five-target signed comparison](benchmarks/ss128-cofactor-batch-2026-12-26/README.md)
raised aggregate trial rate by 18.9%, with all fourteen proofs independently
and natively verified. `ECDLP_QUARTIC_COFACTOR_BATCH=8|16|40` selects a size
for controlled experiments; 128-bit fields default to 16 and other widths
retain one full-family batch.

## Current curve catalog

Version 0.7.8 pins upstream [v4.16.0](https://github.com/grittygrease/ecdlp.live/releases/tag/v4.16.0) core revision [`6d691ecc`](https://github.com/grittygrease/ecdlp.live/tree/6d691ecc98348acac60a550ab3cf5074d915ec5c) and covers all 40 daily curves in that catalog. The tagged v0.7.3 release pins the earlier v4.9.0 core and covers 34; v0.7.0 covered 22. Use `ecdlp curves` for the exact supported IDs and backend capabilities.

Version 0.7.18 pins upstream [core revision `07a74e05`](https://github.com/grittygrease/ecdlp.live/tree/07a74e0560607149c665a9707ae038b182574a82), which adds `ss-68` and `ss-224` for a 42-curve catalog. Both use fixed-width CPU rho and a native Tate/Fp2 route. SS-68 has [independently audited CPU native and MOV solves](benchmarks/ss68-2026-12-13/cpu-comparison.json) and an [audited CUDA rho solve](benchmarks/ss68-2026-12-13/audited-result.json) on the RTX 4090; the rho proof was accepted as [#3251](https://ecdlp.live/proof/3251). Version 0.7.19 adds the [audited SS-68 fixed-generator solve](benchmarks/ss68-2026-12-13/prepared-audited-result.json) using public precomputation. Fresh SS-68 CPU `auto` runs now choose MOV. An existing `weierstrass` native checkpoint continues with native rho, and an existing `tate-fp2` checkpoint continues with MOV; if both default checkpoint paths exist, select one explicitly with `--checkpoint`. SS-224 has correctness coverage but no completed workstation solve. The upstream project authored the curve parameters and challenge derivation; this client adds the local backends and independent validation.

v0.7.47 pins [core revision `77f8b500`](https://github.com/grittygrease/ecdlp.live/tree/77f8b5008cb0033b19a9010e918e006e66f4d178) for the site's 44-curve December 17 catalog. `ss-512-trapdoor` uses eight-limb native rho and the verified native Tate/Fp² route. `rfc6509` has a 1,024-bit field, beyond the nine-limb native rho limit; `auto` uses generic CPU rho, and explicit `native` is rejected before launch. Its k=2 pairing and finite-field NFS are not implemented here. Neither new curve has a completed workstation solve. [Archived official parameters and signed-target vectors](validation/curve44-2026-12-17/README.md) are checked against the pinned core in tests.

Version 0.7.63 adds the site's December 19 `char3-97` and `char3-163` challenges, which are absent from that pinned Rust core. Their [project-authored parameters and wire rules](https://github.com/grittygrease/ecdlp.live/blob/main/worker/src/char3.ts) are implemented independently in native Rust: GF(3^97) and GF(3^163) arithmetic, hash-to-curve derivation, compressed-point decoding, low-s ECDSA proof verification and signing. Without `--field-logs`, `solve --curve char3-97|char3-163 --backend auto|generic` uses the checkpointed CPU rho engine with shared batched inversions; `daily` can select either curve. The routes are checked against the site's signed targets and [published `char3-97` proof #3641](https://ecdlp.live/proof/3641), plus a complete rho recovery on a small characteristic-three fixture. The subgroup sizes are 151 and 259 bits, so generic rho is not a realistic workstation solve for either. Their embedding degree is six. Version 0.7.68 adds an internal, exact reduced Tate pairing over GF(3^(6m)) for both curves. Tests cover subgroup order, bilinearity, independent tower arithmetic, and signed site-derived targets. This Rust-only pairing path has no field-log backend; the optional native QPA path below supplies one. CUDA and cluster compute are not supported for these two curves.

The [December 21 leaderboard snapshot](benchmarks/leaderboard-2026-12-21.json) lowers the site's effective-work estimates for these two challenges to 40 and 44 bits. Public [Char3-97 proof #3747](https://ecdlp.live/proof/3747) and [Char3-163 proof #3755](https://ecdlp.live/proof/3755) identify an independently developed native C++20 QPA solver in their client metadata. Those estimates and records concern characteristic-three finite-field logarithms after a pairing; they do not describe the cost of this client's generic curve rho. The [optional credited native QPA integration](char3-qpa.md) builds reusable factor bases and enters the existing signed-proof pipeline. It completed both original December 24 workstation targets in [3.422 s and 14.499 s](validation-char3-qpa-2026-12-24/README.md) after separate public preparation, passed the released verifier and site checks, and was accepted as [proofs #3935](https://ecdlp.live/proof/3935) and [#3936](https://ecdlp.live/proof/3936). CUDA QPA remains unavailable.

The current source adds `bn-160`, introduced by the site on December 23, for a 47-curve catalog. The [site's BN-160 definition](https://github.com/grittygrease/ecdlp.live/blob/fabaa99f363fd8f2db3f7116289c2eee5da42235/worker/src/curves.ts) supplies its field, generator, order and hash-to-curve domain. Native Rust derives the signed daily target, validates the SEC1 public key, signs and verifies low-s ECDSA proofs, and can resume checkpointed generic CPU rho via `solve --curve bn-160 --backend auto|generic` or `daily`. Two independently published daily target encodings are regression vectors. The pinned core has no BN-160 ID, so this client passes the curve parameters and domain tag explicitly; its internal BN-128 selector is used only for the core signer/verifier's SHA-256 choice. BN-160 has an approximately 80-bit generic rho work factor. There is no complete workstation solve, pairing/NFS backend or CUDA route for it.

| Additions in v0.7.4 | Automatic CPU route | Additional support and limits |
| --- | --- | --- |
| MNT6-124, MNT4-298 | Fixed-width batched rho | k=6/k=4 pairing and exTNFS remain missing |
| BLS12-184/256, BLS24-509 | Fixed-width batched rho with verified six-point symmetry | Pairing and tower NFS remain missing |
| SS-512 | Eight-limb batched rho | Native Tate/Fp2 route via `--backend mov`; complete NFS remains missing |

| Additions in v0.7.1 | Automatic CPU route | Additional support and limits |
| --- | --- | --- |
| Curve125, ECCp-131, BrainpoolP256r1 | Fixed-width batched rho | Strict subgroup and encoding checks; Curve125 uses the project's short Weierstrass model and cleared subgroup |
| secp144k1 | Fixed-width batched rho | Verified six-way cubic/negation symmetry |
| BN-96 | Fixed-width batched rho | CPU six-way cubic/negation symmetry; CUDA full-point and [solved cubic-orbit route](benchmarks/bn96-2026-12-17/README.md); pairing/NFS route remains absent |
| P-521 | Nine-limb batched rho | Project SHA-512 message hashing and 66-byte coordinates/scalars |
| SS-320, SS-384 | Five/six-limb batched rho | Native Tate/Fp2 rho via `--backend mov`; full NFS recovery remains missing |
| CP3-240, MNT6-159 | Fixed-width batched rho | Coordinate and scalar widths differ on CP3; k=3/k=6 pairing and TNFS methods remain missing |

| Additions in v0.7.5 | Automatic CPU route | Additional support and limits |
| --- | --- | --- |
| Ed448 | Seven-limb batched rho through a verified Edwards-to-Weierstrass map | Native negation orbit; final scalar is checked on the original Edwards curve. The older generic route remains available with `--backend generic` |
| FourQ | Negation-aware CPU rho with fixed-width, batched GF(p²) affine additions | Coordinates use 127-bit Mersenne arithmetic. The main 64-walk batch shares one extension-field inversion; corrective doubles share another when needed. The default generic route identifies `P` and `-P`, corrects same-branch steps, and escapes detected short cycles. `--orbit none` selects the original unquotiented walk. Checkpoints are separate and final answers are verified in the original FourQ group. The large subgroup still makes a laptop full solve impractical |

All routes retain bounded distinguished-point storage, target-bound checkpoint validation and final scalar verification in the original group. Recognition and correctness coverage do not establish practical recoverability. There are no complete daily solve benchmarks for the six v0.7.4 additions. CUDA and network cluster compute support nine curves in v0.7.18, including BN-96 and SS-68; v0.7.10 supported seven. SS-68 has complete independently audited CPU native, CPU MOV and CUDA solves on one signed target; the other new large curves do not.

Independent Python integer arithmetic checks 21 selected Weierstrass generators, subgroup orders, compressed keys and deterministic signatures. The six latest curves include exact cofactor and embedding-degree checks; SS-512 and BLS24-509 use SHA-512 for ECDSA message hashing while retaining SHA-256 nonce derivation. The two Edwards groups additionally have point arithmetic, encoding, subgroup, collision and signature tests. These known-scalar checks are correctness tests, not curve-solve benchmarks. See the [v4.16.0 integration validation](validation-v416-curves.md) for the exact scope.

## Choosing a method

The puzzle is Q = dG: recover the integer d from two known points. Collision searches build points aG + bQ while remembering a and b. If two different constructions meet, their coefficients usually reveal d. The answer is always checked against the original curve before a proof can be signed.

Pollard rho needs roughly the square root of the subgroup size in group operations. Faster arithmetic and more processors help, but do not remove this exponential growth. A short kernel benchmark measures arithmetic throughput; it is not evidence of a completed large challenge.

| Curve family | Automatic CPU route | Additional native method | Remaining algorithm gap |
| --- | --- | --- | --- |
| ECDLP-36/52/64, SS-36/52 | Existing small-curve engine | Fixed-width rho on all five; MOV/Fp2 rho on SS; prepared CUDA BSGS on 36/52 and fixed-generator CUDA search on all five | No claim of optimal performance on every CPU |
| ECDLP-80/96 | Existing specialized Crandall rho | Experimental word-sized negation, seed replay, combined seeded negation; general fixed-width rho with optional negation; tagged fixed-generator CUDA search for ECDLP-80 and resumable experimental public-table construction for ECDLP-96 | Complete signed ECDLP-96 precomputed solve, further matched fixed-generator comparisons and SIMD/GPU tuning |
| ECCp-109, secp112r1, P-160/192/256/384 | Fixed-width batched rho | Optional negation quotient | Architecture-specific arithmetic tuning |
| Ed25519 | Fixed-width batched rho | Exact birational curve conversion, optional negation | Compare against a tuned projective Edwards implementation |
| secp256k1 | Fixed-width batched rho | Verified six-point automorphism quotient | GPU/SIMD tuning |
| SS-68/128/192/224/256 | Fixed-width batched rho | Native reduced Tate pairing and Fp2 rho; SS-128 also has three signed solves with certified precomputed NFS logs and bounded smooth-lift search; SS-68 has CUDA rho | General native extension-field NFS descent |
| MNT4-126 | Fixed-width batched rho | Certified native signed-ate/Tate Fp4 reductions | Native exTNFS and further pairing tuning |
| BN-96/128 | Fixed-width batched rho | Verified six-point automorphism quotient | Pairing/NFS route requires a demonstrated practical advantage |
| BN254, BLS12-381 | Fixed-width batched rho | Verified six-point automorphism quotient | Native pairing plus exTNFS/SexTNFS |
| MNT6-124, MNT4-298 | Fixed-width batched rho | Optional negation quotient | Native pairing plus exTNFS |
| BLS12-184/256, BLS24-509 | Fixed-width batched rho | Verified six-point automorphism quotient | Native pairing plus tower NFS |
| SS-512 | Eight-limb batched rho | Native reduced Tate pairing and Fp2 rho | Native extension-field NFS |

This is not a complete implementation of the fastest known attacks on every pairing curve. In particular, neither MOV alone nor a faster finite-field rho kernel supplies the NFS/TNFS algorithms needed to claim that coverage. The prepared SS-128 smooth-lift route below has recovered three signed targets; the rho routes have not recovered a large pairing challenge.

The four additions (`eccp-109`, `ss-192`, `ss-256`, `mnt4-126`) require v0.6.0 or later. SS-192/256 also use the native Tate/Fp2 path and polynomial, factor-base and full Schirokauer-map components. Their wider maps use six/eight machine limbs modulo the squared subgroup order. The development build after v0.6.0 also collects and verifies their relations with fixed 192-bit norms; the published v0.6.0 collector retains its earlier coefficient-width limit. MOV walk seeds use joint fixed-width exponentiation of the already verified pairing images, avoiding repeated curve multiplications and Miller loops during startup. The resulting points and coefficients are checked against the original curve/pairing reference in tests. These components do not provide a complete NFS solve. MNT4-126 uses curve rho for participation; a [certified native Tate/ate Fp4 reduction](mnt4.md) supplies its curve-to-field component. TNFS recovery remains outstanding.

## Fixed-width CPU engine

`src/fixed.rs` uses pinned crypto-bigint Montgomery arithmetic. Coordinates and coefficients stay in fixed-size values in the search loop; arbitrary-precision integers are used for setup, reference calculations, checkpoint encoding and final validation. Arithmetic widths are selected from both field and subgroup sizes, including P-160's 161-bit subgroup order.

`src/native.rs` uses 64 r-adding branches and 64 distinguished-point map shards. Each worker maintains 128 affine walks for fields up to 128 bits, or 64 for larger fields, sharing one inverse per ordinary batch. Exceptional additions, doubling, inverse pairs and the identity follow explicit paths. Scratch buffers are reused.

Ed25519 is converted exactly through its Montgomery model to a short Weierstrass curve. Final answers are checked using the original Edwards group. Tests compare mapped arithmetic with the original group; the conversion changes the representation, not the discrete logarithm.

## Automorphisms and cycles

v0.7.1 offers `solve --backend crandall` for ECDLP-36/52/64/80/96 and SS-36/52 in 64-bit builds. This combines compile-time small-prime coordinate arithmetic with the native engine's batched inversion, negation quotient, cycle handling, bounded point store and checkpoints. Scalar arithmetic remains Montgomery. Choose `--orbit none` for a comparison without the quotient. Automatic routing remains unchanged because completed daily solves have not shown a benefit; use the [running solve record](benchmarks.md) for measured results.

This method has its own checkpoint representation and default filename. Montgomery-native checkpoints and legacy automatic 80/96-bit binary checkpoints remain separate; a mismatched file is refused. The explicit method is also available in `daily init --backend crandall` for supported curves.

v0.7.3 also offers `solve --backend word-negation` for ECDLP-80/96. It applies the sign quotient directly to the specialized word-sized walk, checks for short even cycles and escapes them by doubling a cycle representative. Its checkpoint format and default path are separate from the automatic word walk. Two [complete original signed ECDLP-80 solves](benchmarks.md#40-bit-cpu-single-target-solve) are recorded, including a same-target comparison with `word-seeded-negation`. The method remains opt-in pending more matched targets and ECDLP-96 evidence; the [technical guide](technical.md#ecdlp-80) gives a command and the cycle reference.

The experimental `word-seeded` route for ECDLP-80/96 removes per-step scalar-coefficient updates from the specialized additive walk. Distinguished points retain each walk's seed and length; a collision triggers exact path replay, coefficient reconstruction and original-curve scalar verification. Its checkpoint and engine identity are separate. One [original signed ECDLP-80 target](benchmarks/cpu80-seeded-2026-12-12/audited-result.json) completed on the workstation and was accepted as [site proof #3215](https://ecdlp.live/proof/3215). ECDLP-96 and a matched multi-target wall-time comparison remain necessary before changing automatic routing.

The development `word-seeded-negation` route combines this coefficient replay with a canonical point-negation walk. Short even cycles choose a deterministic representative and escape by doubling; replay repeats the same choices and reconstructs the signs of both coefficients before solving the collision equation. It has a distinct checksummed checkpoint, including the parity rule for saved points. A [complete signed ECDLP-80 solve](benchmarks/cpu80-seeded-negation-2026-12-12/audited-result.json) passed native and independent checks on the same target as the `word-seeded` proof. Its monotonic solver time was 4,399.556 s, compared with 10,926.990 s for `word-seeded`. This single random-walk outcome does not establish an expected speedup; more matched solves and ECDLP-96 evidence are needed before changing automatic routing.

Negation identifies P and -P, reducing the effective search space by two. For secp256k1, BN-128, BN254 and BLS12-381, the native engine derives a cube root beta in the coordinate field and its matching scalar lambda. It checks lambda G = (beta Gx, Gy) before enabling the six-point quotient. Coefficients are multiplied by lambda or negated whenever the point representative changes.

Quotients introduce short, fruitless cycles. The implementation uses the doubling countermeasure from section 3.3 of [Bos, Kleinjung and Lenstra](https://www.joppebos.com/files/negation.pdf), followed by per-walk Brent cycle detection. Detected short cycles choose a deterministic minimum representative and force a doubling step; longer cycles and exceptionally long paths are reseeded. This is an implementation adaptation, not a claim to reproduce the paper's measured performance.

An orbit of size six suggests a square-root-of-six reduction in collision work under the random-walk model. It does not guarantee that wall-clock speedup: canonicalization, extra doublings, cycle handling, distinguished-point delay and processor behavior all matter. Compare `--orbit none`, `negation`, and `endomorphism` on the intended machine. All workers sharing a checkpoint must use the same orbit.

## Native supersingular reduction

For SS-36/52/68/128/192/224/256/320/384/512, `src/pairing.rs` implements a reduced Tate pairing using the distortion map (x,y) -> (-x, i*y), with i squared equal to -1. Miller evaluation and final exponentiation map G and Q into the same prime-order subgroup of Fp2. Vertical factors in Fp are eliminated only because the final exponent annihilates them. Tests compare this optimization with full-denominator Miller evaluation and check nondegeneracy, subgroup order and bilinearity.

The native Fp2 rho kernel uses three base-field multiplications per ordinary complex product and no batch inversion. Conjugation supplies the inverse/negation quotient in this norm-one subgroup. Original-curve validation remains mandatory after recovering a logarithm.

```powershell
./target/release/ecdlp.exe bench-native --curve ss-128 --mov --orbit negation --threads 1 --seconds 10
./target/release/ecdlp.exe solve --backend mov --curve ss-36 --handle YOUR_HANDLE --max-seconds 60
```

The reduction preserves the subgroup order, so finite-field rho still has square-root complexity. SS-128's roughly 126-bit subgroup therefore remains around 2^63 rho work before constant factors. The project's much lower NFS estimate cannot be used as this engine's work estimate.

## What a native NFS/TNFS implementation still requires

Development builds add [bounded native polynomial search](sieve.md#search-and-rank-alternative-conjugation-pairs) for the five supersingular fields. It compares primitive conjugation alternatives using sampled norm size and projective root properties, with exact standalone certificates and an independent search auditor. A matched SS-128 grid improves accepted-row rate, but changing the quadratic field requires a new unit witness and logarithm precomputation. The score and raw row gain do not establish full-rank logs or a complete NFS solve.

A complete solver needs compatible polynomial selection, relation collection and cofactorization, filtering, sparse linear algebra modulo the subgroup order, logarithm reconstruction and individual descent for both G and Q. Each stage must be validated before results become eligible for signing. Extension-field algorithms need additional constructions; [CADO-NFS's own DLP documentation](https://raw.githubusercontent.com/cado-nfs/cado-nfs/master/README.dlp) describes the extra polynomial/descent requirements and its limited integrated Fp2 route.

The [experimental native sieve pipeline](sieve.md) includes certified SS Fp2 conjugation polynomials, ordinary degree-one factor bases, opt-in quadratic exceptional factors, relation collection and cofactorization, Schirokauer maps, Pell or relation-derived quadratic unit witnesses, filtering, sparse modular linear algebra and certified virtual ideal logarithms. Small smooth-lift targets can use those logarithms to recover and verify the original curve scalar; `solve --field-logs` can then produce a participant proof. The [daily runner](daily.md#run-ss-128-with-certified-logs-on-the-cpu) can make a bounded attempt with a certified bundle each UTC day. Independent Python auditors accompany the certificates. A real SS-36 workload validates this integration, including four new exceptional logs reconstructed against a certified basis. On SS-128, a 73,626-equation full-rank system produced certified factor-base logs, and bounded smooth-lift searches [solved December 13](benchmarks/ss128-nfs-2026-12-13/audited-result.json), [December 14](benchmarks/ss128-nfs-2026-12-14/audited-result.json) and [December 15](benchmarks/ss128-nfs-2026-12-15/audited-result.json) signed targets with the same logs. Optional pre-beacon loading retains the complete rank verification while moving its latency before the signed target is known; an [offline signed validation](benchmarks/ss128-preload-2026-12-15/audited-result.json) measured the distinction. Development builds can also discover bounded decreasing ordinary-ideal descent trees using durable special-q journals, and a shared workspace dispatches missing factors automatically from field and curve target searches. General large-field individual descent, tower-field exceptional arithmetic and representative complete-solve comparisons remain unfinished. BN254 and BLS12-381 also need extension-field pairing arithmetic and tower-NFS variants. The catalog therefore keeps `pairing_nfs: false`; these three SS-128 solves do not establish a general NFS/TNFS solver or state-of-the-art throughput.

The relation collector now has a five-limb norm mode for bounded SS-320/384/512 grids. Exact-resultant and factorization tests pass; three end-to-end 272-cell grids completed with zero smooth rows. This widens the collector but does not provide certified logs or complete solves for those fields.

## CUDA change

The CUDA curves use binary extended GCD inversion instead of Fermat exponentiation. Initialization with R squared returns an inverse already in Montgomery representation; modular halving preserves a possible 97th carry bit. Walk states stay in coalesced device storage rather than a per-thread array of eight complete points. Batch arithmetic is shared between local-array reference tests and the production coalesced accessor; the CPU harness executes the exact production indexing and output code too.

Version 0.7.11 adds `bn-96` to this same arithmetic engine. Its coordinate and subgroup moduli fit three 32-bit limbs. Standalone solves, daily profiles and cluster jobs share one supported-curve list. The default CUDA route searches full G1 points and recognizes opposite-point collisions on the host; the native CPU route can use the verified six-point cubic/negation quotient. The opt-in `--cuda-cubic-orbit` route canonicalizes every GPU walk step and tracks its orbit phase. Jump coefficients are precomputed in six inverse phase bases; the host converts emitted coefficients back to the original group. The first full-size quotient run stopped producing distinguished points despite a rising operation counter, revealing short changing-branch cycles missed by the earlier correction. The revised v4 walk packs a rolling cycle anchor into the existing phase word and takes a relation-preserving doubling escape on a repeat. Its separate checkpoint schema prevents reuse of the prior walk's records. On the original signed December 13 challenge, a 210-second RTX 4090 diagnostic produced 834 distinguished points without the earlier plateau, and an uncontended continuation exceeded 3,200 points at about 3.17 billion operations/s. A later 21.6-hour v4 search recorded 863,181 distinguished points without a solve; 4,087 checkpoint records passed an [independent Python orbit and coefficient audit](../scripts/audit_cuda_cubic_checkpoint.py). These incomplete-search observations are excluded from actual-solve benchmarks. The published v0.7.45 CUDA client later completed the [original signed December 17 BN-96 target](benchmarks/bn96-2026-12-17/README.md) after 45,570.486 s of cubic-orbit compute and the site accepted proof #3511. A same-machine end-to-end speed comparison with default full-point rho remains unmeasured. Wider BN/BLS curves and pairing/NFS algorithms still require additional engines.

ECDLP-64, ECDLP-80 and ECDLP-96 also have an opt-in `--cuda-negation-orbit` L2 walk. These curves lack the BN-96 cubic map, but every point has an opposite with the same x-coordinate. The GPU keeps one canonical sign and a one-bit phase; each phase has its own inverse-basis jump coefficients. A rolling fingerprint detects short cycles and doubles the point to escape. The host restores ordinary coefficients before collision recovery and verifies emitted points against the CPU group. Version 2 selects the even Montgomery y-coordinate with one bit test; its distinct checkpoint schema rejects version 1 walk state. RTX 4090 checks cover initial states, two-step CPU/device replay and a forced changing-branch cycle. Complete signed [ECDLP-64](validation/cuda-negation64-2026-12-17/README.md) and [ECDLP-80](benchmarks/cuda-negation-2026-12-13/audited-result.json) version 1 solves passed native and independent checks. [Matched ECDLP-64 version 2 solves](benchmarks/cuda-negation-parity-2026-12-19/README.md) show a small on-device operation-rate gain; ECDLP-80/96 version 2 still lack complete-solve benchmarks. Full-point L2 remains the default.

The [BN-96 validation record](validation-bn96-cuda.json) covers RTX 4090 arithmetic, forced scalar carries, exceptional additions, three independent assignment buffers, daily initialization and signed cluster preparation. The native daily key matches the public December 11 challenge. All seven earlier curves passed bidirectional job loading with the published v0.7.10 client and exact transition-table hashes. The record contains no BN-96 solve time.

Offline NVRTC 12.9 compilation reduced the search entry from 254 to 56 registers for `sm_89` (RTX 4090), and from 255 to 94 for `sm_120` (RTX 5090). Both new targets report zero spill stores/loads and a 224-byte stack frame, reduced from 608 bytes. The baseline here is the development kernel with binary inversion before the storage change, not the published v0.3.0 binary. The extra state-buffer traffic is a real tradeoff: these resource reductions do not prove a runtime speedup. Driver-JIT resource counts may also differ. See the [compiler report](validation-gpu-resources.json).

From a source checkout, reproduce the audit without a GPU using the standard NVRTC library (avoid the Windows `.alt.dll` variant):

```powershell
python scripts/cuda_resources.py --library C:/path/to/CUDA/bin/nvrtc64_120_0.dll --arch sm_89 --arch sm_120
```

Use an NVRTC runtime that supports each requested architecture. NVIDIA documents [NVRTC compilation and resource options](https://docs.nvidia.com/cuda/nvrtc/index.html). The published v0.7.9 build passed `cuda-check` on an RTX 4090 and produced six [independently audited complete daily solves](benchmarks-2026-12-11-v0.7.9-cuda.md), including ECDLP-80 in 301.138 s. `cuda-check` covers arithmetic, batch, prewarming and session-reuse diagnostics. `scripts/test-cuda.ps1` collects fresh signed daily solves and times only complete native-verified proofs; the separate publication audit supplies independent verification. Compare 32,768 and 65,536 GPU threads using fresh original daily targets and output directories. More concurrent walks also increase distinguished-point detection delay, so the largest grid is not automatically the fastest complete solver.

Legacy `bench-cuda` JSON exposes engineering setup and kernel/search diagnostics. Those rates are excluded from the actual-solve benchmark record. The workstation collector measures the complete solve process, including setup and proof output; interrupted searches contribute no solve time.

## Prepared CUDA baby-step/giant-step

The optional small-curve engine stores full Montgomery x coordinates for baby points `jG`, identifying both point signs. Giant centers are spaced by `2m+1`; the centered intervals cover the complete subgroup. A lookup recovers candidates `i(2m+1) ± j mod n`, and the CPU checks each against the original public key. The table size stays below half the odd subgroup order, so baby x keys are unique. Empty sentinels lie outside the field. Atomic insertion, bounded probing, complete exceptional additions, target validation and final original-group verification remain enforced.

GPU seeds use Jacobian formulas; the affine search shares one inversion across eight independent points. Explicit 128-thread blocks respect measured register limits, and bounded launches retain scratch state between chunks. CPU differential tests execute the exact seed, table and search code, including identities, both signs, wrapped scalars and continuation. CI compiles both CUDA modules through NVRTC. This engine currently supports four 36/52-bit curves; the eight-curve rho engine and its job format remain separate.

The [actual BSGS record](benchmarks-2026-12-11-cuda-bsgs.md) includes cold solves, prepared signed-target reuse, thread comparisons and simultaneous CPU/CUDA sprint rehearsals. Public-table setup and complete online proof timings are reported separately. BSGS does not establish competitive NFS/TNFS coverage. The separate [ECDLP-96 CUDA rho solve](benchmarks.md#48-bit-cuda-checkpointed-solve) supplies one complete original signed result at 48 bits of effective security.

## External comparison

[MAXSIM's proof #1371](https://ecdlp.live/proof/1371) recovers the December 7 UTC ECDLP-96 target. Its [public bundle](https://ecdlp.live/api/proof/1371/bundle) passed this participant's beacon, target-derivation and signature verification. The bundle reports 2,892,106 ms of compute time; the site's 2h 23m 42s is elapsed time since midnight, not the computation duration.

The supplied screenshot claims eight RTX 5090s, 191.1 billion aggregate operations/s, 542.5 trillion operations, 258.7 million distinguished points and a 60-register spill-free kernel. Those performance and hardware claims have not been independently verified. The claimed aggregate rate is about 23.9 billion operations/s per GPU; a single RTX 4090 is a different hardware configuration. The proof establishes a valid solution, not the method, operation count or GPU rate. Our implementation is single-device and bounds its distinguished-point table; it does not currently offer their claimed eight-device configuration or table scale.

## Validation and measurement

See [native validation](validation-native.json) for the measured baseline comparison and test scope. Performance was measured on a Core Ultra 7 155H while an unrelated 22-thread 80-bit solve continued running. These short, contended single-thread measurements are useful for detecting major regressions; they are not stable workstation capacity estimates or full-solve speedup claims. Specialized 80/96-bit engines were retained after the comparison.

The initial three-second comparison measured the following million operations per second, using one worker. The plain native column uses the same unreduced search space as the reference; the orbit column includes quotient bookkeeping and corrective operations.

| Curve | v0.3 reference | Native, no orbit | Native, default orbit |
| --- | ---: | ---: | ---: |
| secp112r1 | 0.170 | 3.857 | 3.099 |
| P-160 | 0.117 | 1.658 | 1.068 |
| P-192 | 0.175 | 1.570 | 1.375 |
| Ed25519 | 0.059 | 0.815 | 0.694 |
| secp256k1 | 0.132 | 0.751 | 0.362 |
| P-256 | 0.129 | 0.784 | 0.487 |
| P-384 | 0.081 | 0.217 | 0.187 |
| SS-128/192/256 | 0.151 | 3.696 | 3.198 |
| MNT4-126 | Fixed-width batched rho | Certified native Tate/Fp4 reduction | Optimized ate pairing and native exTNFS |
| BN-128 | 0.181 | 3.633 | 2.287 |
| BN254 | 0.096 | 0.533 | 0.386 |
| BLS12-381 | 0.076 | 0.298 | 0.176 |

A separate five-second SS-128 comparison measured 4.29 million operations/s for plain curve rho, 2.55 million for its negation quotient, 3.69 million for plain MOV/Fp2 rho and 3.71 million with the Fp2 conjugation quotient. Even mathematically identical negation/fallback-endomorphism configurations varied substantially under load. MOV remains an explicit experimental route; the data does not establish a universal winner or an end-to-end speedup.

The tests cover both field and scalar arithmetic against big integers; catalog group/native-model and coefficient invariants; batched versus scalar steps for every CPU orbit; exceptional points; verified cubic maps; nontrivial collision recovery; complete 36-bit solves with and without negation; complete MOV/Fp2 recovery; and checkpoint binding, limits, resume and corruption rejection. Source-build CUDA arithmetic is checked separately across eight curves. The v0.7.9 RTX 4090 hardware self-test passed the original seven curves; six original daily proofs passed native and independent checks. Other GPUs, multiple devices and cluster execution still need hardware validation.
