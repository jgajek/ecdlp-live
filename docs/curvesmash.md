# CurveSmash: applicable methods and integration status

This records the review requested on December 7, 2026. Sources are the [official challenge](https://www.yukon.org/curvesmash?track=secp256k1-ecdlp), [Bezerra and El Housni's judge analysis](https://www.yukon.org/judge-analysis/smashing-tnfs-part-1.html), and Gautam Botrel's [Twisted Towers preprint, 2026/2831](https://eprint.iacr.org/2026/2831), revised December 2. The preprint abstract was inspected; downloading its full PDF returned HTTP 403. Its detailed constructions have not been independently checked here. The paper is distributed under CC BY.

CurveSmash scores use track-specific reference costs. They are not elapsed times for this client. Tracks that supply powers of an unknown scalar have different inputs from our daily challenges; their auxiliary-input attacks cannot simply be transferred.

## What applies

The judge analysis highlights one-sided sieving followed by secondary-norm processing, signed sparse arithmetic, symmetry-selected unit maps, unit-associate deduplication, embedding-aware sieve regions, higher-order tower automorphisms, product-form filtering and block Wiedemann. The newer preprint also describes higher-order cyclotomic/CM towers, exact unit domains and bivariate cofactorization. These are research and implementation inputs, rather than evidence that our solver already implements a complete tower attack.

| Method | Current native client |
| --- | --- |
| Signed sparse arithmetic | `Matrix::apply` already avoids Montgomery multiplication for +1 and -1 entries. Filtering uses the same shortcut. |
| Frobenius-selected unit coordinates | Implemented and independently audited for the fixed Phi8/quadratic SS family. SS-128 now has a certified relation-derived unit witness. Higher-rank tower fields need their own proofs. |
| One-sided detection | New opt-in `collect-relations --sieve-first` path supports either polynomial side. |
| Associate/Frobenius duplicate work | `collect-batch --frobenius-q` proves exact signed-rotation coverage before suppressing conjugate q jobs. Versioned norm-based cofactor seeds preserve bounded attempts across that rotation. General higher-rank unit domains remain unfinished. |
| Recorded elimination pivots | Bounded degree-one/two/three filtering retains reverse reconstruction. Larger-degree product-form filtering and block Wiedemann remain unfinished. |
| Shaped sampling regions | Opt-in `--quadratic-root` samples exact rational strips near a real zero of the SS quadratic norm, including special-q grids. Whole-grid bounds and independent position/factor audits are implemented; general norm-balanced regions and unit domains remain unfinished. |
| Tower automorphisms | BLS/BN polynomial construction, exact embeddings, ideal actions and finite-field isomorphisms remain to be implemented and verified before use. |

## Exact first-side collection

After v0.5.1, `--sieve-first quartic` or `--sieve-first quadratic` selects the first side. When at most 64 cells in a block can meet that side's current cofactor bound, an immutable tree of products of ordinary primes on the other side locates each survivor's small factors by exact GCDs. All repeated prime powers are divided from the original norm. Dense blocks retain ordinary root sieving on the other side. The selected side must fit the actual polynomial pair: the first matched-grid SS-128 test found quartic-first slightly slower than baseline, motivating explicit side selection rather than assuming the research's quartic-first choice transfers unchanged.

This is a bounded, direct prime-product implementation, not the full scaled-remainder-tree/FFT machinery discussed in the research. It uses the existing factor-base limit of one million, with 128-bit norms on the smaller fields and the development collector's three-limb norms on SS-192/256. It does not allocate extrapolated, full-production replay tables.

The remaining cofactors go through the existing proved-prime engine. Every accepted row still receives independent exact resultant, factor-product, ideal-root, denominator and Schirokauer checks on **both** sides. The saved manifest and mathematical row format are unchanged, so a journal can resume with either collection strategy. A quadratic-only unit journal is rejected by `--sieve-first`: that separate mode deliberately does not certify a quartic divisor.

```powershell
./ecdlp.exe sieve collect-relations --factor-base base.json --directory relations --large-primes 0 --sieve-first quadratic --seconds 60
./ecdlp.exe sieve collect-relations --directory relations --sieve-first quadratic --seconds 60
```

The option remains explicit while measured workloads determine where it helps. Default collection retains the existing strategy.

On the local Windows 11 x64 Intel Core Ultra 7 155H, three alternating-order comparisons per strategy used the same binary and a 33,558,528-position grid. With fully smooth relations and base bound 100,000, SS-128 quadratic-first reduced median wall time from 5.385 to 3.947 seconds (26.7% less time). SS-36 quartic-first, with base bound 10,000, reduced 2.733 to 2.515 seconds (8.0%). All runs finished the grid and produced identical independently audited mathematical rows: 58 for SS-128 and 684 for SS-36. This covers collection on two fixed workloads, not complete NFS or comparison with an external implementation. [Raw runs and audit hashes](validation-selective-sieve.json) record the scope, ordering and product-tree telemetry; payload bit counts exclude allocation overhead and total process RAM was not measured.

## Evidence required before further adoption

A bounded batch product/remainder-tree prototype was also tested against the committed selective-side collector. It computed the ordinary-prime product modulo a tree of up to 64 survivor norms, then used exact GCDs to locate factors and stripped repeated powers from the original norms. Its 13 native relation tests passed, and all 12 timed journals produced identical independently audited rows. However, three alternating-order runs per binary increased median wall time from 4.395 to 4.692 seconds on SS-128 (6.8%) and from 3.290 to 3.470 seconds on SS-36 (5.5%). The prototype was rejected; production still uses individual prime-product queries. These measurements do not reject scaled/FFT remainder trees at larger sizes. [Prototype measurements](validation-batch-remainders.json) record the actual bounded implementation and its limits.

The source-tree comparator refuses existing output directories, requires completed equal grids and identical manifests, records binary/factor-base hashes, and independently audits every row after timing. To compare two builds on your own factor base:

```powershell
python scripts/benchmark_selective.py --before ./ecdlp-before.exe --after ./ecdlp-after.exe --factor-base base.json --side quadratic --out benchmarks/my-comparison
```

Each new tower needs native irreducibility and common-field proofs, a verified map from the pairing implementation, exact ideal-orbit actions and independently checked unit corrections. Filtering changes must preserve rank and reconstruction; larger solvers must verify original residuals and uniqueness before certifying ideal logs. Compare wall time, setup, memory and end-to-end solve cost on the same hardware.

The preprint explicitly reports that no full-size attack was executed and identifies extrapolated filtering and very large memory demands. We will not substitute normalized estimates or benchmark-specific early-abort policies for a complete verified solve. The [full development objective](development-plan.md) remains active.
