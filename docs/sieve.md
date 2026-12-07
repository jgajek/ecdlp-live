# Native sieve development

The development executable contains a sparse modular linear-algebra component for the future native NFS/TNFS pipeline. It does **not** yet collect NFS relations, recover factor-base logarithms or perform individual descent. `solve --backend mov` still uses finite-field rho; `pairing_nfs` remains false. These component certificates are not participant proofs and cannot be submitted to ecdlp.live.

## Linear systems and certificates

Relations eventually give equations between unknown logarithms, modulo the curve's prime subgroup order. The new component accepts sparse integer coefficients, uses fixed-width Montgomery arithmetic, and either solves a square system `A*x=b` or finds a nonzero vector with `A*x=0`. The `curve` selects a published subgroup modulus, rather than accepting an unverified user-supplied prime.

Try the included four-variable SS-128 example from a release or source checkout:

```powershell
./ecdlp.exe sieve linear --system fixtures/sieve-linear-ss128.json --mode solve --out linear-certificate.json
./ecdlp.exe sieve verify-linear --system fixtures/sieve-linear-ss128.json --certificate linear-certificate.json
```

Its unique answer is `[2, 3, 5, 7]`. This is a constructed linear system, not an SS-128 discrete logarithm. The solver checks its residual using native arithmetic, then checks every original input equation again using independent BigUint arithmetic before saving anything. `verify-linear` uses the latter path without repeating the randomized computation. The certificate binds the canonical parsed system with SHA-256, the mode, curve and reduced solution vector. Output files are never overwritten. Computation statistics are telemetry, not a verified performance claim.

Input JSON uses schema `ecdlp-participant/sieve-linear-system/v1`, a curve ID, `columns`, `rows`, and an optional `rhs`. Each row is a list of `[zero_based_column, signed_coefficient]` pairs. Coefficients are signed 64-bit integers; repeated columns are combined modulo the subgroup order, including cancellations. Right-hand-side values and certificate vector entries are reduced lowercase hexadecimal strings without `0x`, leading zeros or a sign; zero is `"0"`. `solve` requires a square matrix and one RHS value per row. `kernel` requires an absent/null RHS and accepts rectangular matrices. An empty row is valid; zero-dimensional matrices are rejected.

Inputs are limited to 64 MiB, 100,000 rows, 100,000 columns and one million supplied coefficient entries. Matrix storage is compressed sparse row form, with no dense matrix or saved Krylov basis. Working storage grows linearly with the dimensions and coefficient count; these are structural limits, not a byte-accurate RAM quota. Each attempt performs a linear number of sparse matrix products and quadratic recurrence work in the column dimension; a product also visits the row offsets. Runtime can be large even for inputs within the limits.

## Optional sparse filtering and reconstruction

Add `--filter` to remove degree-one and degree-two columns before the Wiedemann search:

```powershell
./ecdlp.exe sieve linear --system fixtures/sieve-linear-ss128.json --mode solve --filter --out filtered-certificate.json
./ecdlp.exe sieve verify-linear --system fixtures/sieve-linear-ss128.json --certificate filtered-certificate.json
```

Column degree means the number of remaining equations that contain that variable, after repeated entries and modular cancellations have been combined. With a degree-one column, its equation can be saved for back substitution and removed. With a degree-two column, one equation eliminates the variable from the other. The shorter pivot row is selected, with row index as a deterministic tie-breaker. For pivot coefficient `a` and other coefficient `b`, the retained equation becomes `a * other - b * pivot`; no division or integer truncation occurs during the merge. Merged coefficients use the full native modular width, even when they exceed the signed input coefficient range.

Every removed equation is retained in an in-memory reconstruction trace. After solving the core, back substitution recovers all original variables using one batched modular inversion for the pivot coefficients. Variables absent from the core are free: an inhomogeneous solve chooses zero for them; a homogeneous search can set one free variable to one to construct a nonzero kernel vector. Empty equations are removed only if their constant is zero. A nonzero constant in a zero row is rejected as inconsistent.

No equations are discarded to force a square core. If filtering an inhomogeneous input leaves a rectangular core, the tool reports `used: false` and runs the original unfiltered search. This preserves the baseline search's constraints and conservative failure behavior. A fully eliminated homogeneous system without a free variable has a trivial kernel, so it produces no nonzero certificate. These exact elimination outcomes differ from randomized projection exhaustion, which still proves neither full rank nor inconsistency.

Filtering is opt-in. It can remove an entire sparse chain, but can also add setup cost without reducing a denser system. A degree-two merge is skipped if either input row or its output exceeds 4096 coefficients. Reconstruction history is capped at four million coefficient entries; when a candidate would exceed that cap, it is left in the core. Queue entries are deduplicated and bounded by the column count. Live nonzero count does not increase under the supported merges. These are structural bounds, not a byte-accurate RAM quota; filtering needs extra memory for mutable rows, column incidence and reconstruction.

The `Sparse filter:` JSON line on stderr reports original/core dimensions and nonzero counts, pivot counts, free variables, trace size, and whether the trace cap was reached. Whole-matrix application counts exclude individual filtering row operations; elapsed certificate time includes setup, filtering, search, reconstruction and independent verification, and excludes final output writing. No timing field proves a speedup on a real NFS relation matrix.

Certificates retain their original schema and bind the **original** system. Native residual verification and independent BigUint verification both check the reconstructed full vector against every original equation. The independent verifier needs no filter trace and accepts certificates made with or without filtering. The trace is not yet checkpointed; interrupted computation has the same no-certificate behavior described below.

## Algorithm and failure behavior

The scalar Wiedemann method projects repeated matrix-vector products to a scalar sequence; Berlekamp–Massey recovers its recurrence, and polynomial evaluation constructs a candidate. This follows the coordinate-recurrence approach in [Wiedemann, *Solving Sparse Linear Equations Over Finite Fields*, 1986](https://www.enseignement.polytechnique.fr/informatique/profs/Francois.Morain/Master1/Crypto/projects/Wiedemann86.pdf). Modular coefficients are encoded once; matrix multiplication special-cases the common relation exponents +1 and −1.

For square kernel searches the operator is `A`, including singular and nilpotent matrices. For rectangular searches it is `Aᵀ D A`, with a new nonzero random row diagonal `D` on each attempt. Over a finite field, its kernel must not be assumed to equal the original kernel: every candidate is tested against **all original rows of A**, and a zero vector is rejected. Projection failure can require another attempt; exhaustion never establishes full rank or inconsistency.

`--attempts` defaults to eight (1–64); `--seed` defaults to 42 for reproducibility. Random projections use deterministic SplitMix64 and are not cryptographic randomness. Correctness does not depend on trusting a probability estimate because every result has an exact residual check. `--seconds` defaults to 600 (1–86,400). Ctrl+C, and SIGTERM on Unix, request a cooperative stop. The budget covers native setup and search, with checks between products, row groups and recurrence iterations. Input parsing, individual field operations, final independent verification and output synchronization can extend elapsed time. An unfinished or exhausted computation writes no certificate. A filesystem failure while writing can leave an incomplete output, which verification rejects; preserve it for inspection and use a fresh output path. Linear computation checkpoints are not implemented yet.

## Validation and remaining work

```powershell
python scripts/test_sieve.py --binary ./ecdlp.exe -v
```

Tests check native sparse solves against independent dense BigUint elimination for all 18 subgroup moduli; signed and repeated exponents, transposes, nilpotent and rectangular kernels, isotropic finite-field cases, rejected zero vectors, inconsistent systems, cancellation and deadlines are included. Filtering also has independent rank and full kernel-basis checks on 900 generated matrices over three small prime fields, repeated with tiny trace/fill limits. Process tests compare filtered/unfiltered recovery of a unique 512-variable solution, reconstruct a modular kernel, exercise singular affine solves, inconsistent equations and rectangular-core fallback, and check independent Python residuals, certificate tampering, immutable outputs and actual bounded unfinished runs. These tests do not benchmark a real filtered NFS relation matrix.

This is a scalar baseline. Block Wiedemann, fast polynomial/approximant-basis algorithms, parallel sparse products, resumable Krylov sequences and measured large-matrix performance remain outstanding. The full native pipeline also still needs polynomial selection, relation sieving/cofactorization, general higher-degree/large-scale relation filtering, logarithm normalization, descent, suitable BN/BLS extension-field pairings and independent complete finite-field solves. No state-of-the-art NFS performance is claimed by this component alone.
