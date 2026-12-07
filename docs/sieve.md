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

## Algorithm and failure behavior

The scalar Wiedemann method projects repeated matrix-vector products to a scalar sequence; Berlekamp–Massey recovers its recurrence, and polynomial evaluation constructs a candidate. This follows the coordinate-recurrence approach in [Wiedemann, *Solving Sparse Linear Equations Over Finite Fields*, 1986](https://www.enseignement.polytechnique.fr/informatique/profs/Francois.Morain/Master1/Crypto/projects/Wiedemann86.pdf). Modular coefficients are encoded once; matrix multiplication special-cases the common relation exponents +1 and −1.

For square kernel searches the operator is `A`, including singular and nilpotent matrices. For rectangular searches it is `Aᵀ D A`, with a new nonzero random row diagonal `D` on each attempt. Over a finite field, its kernel must not be assumed to equal the original kernel: every candidate is tested against **all original rows of A**, and a zero vector is rejected. Projection failure can require another attempt; exhaustion never establishes full rank or inconsistency.

`--attempts` defaults to eight (1–64); `--seed` defaults to 42 for reproducibility. Random projections use deterministic SplitMix64 and are not cryptographic randomness. Correctness does not depend on trusting a probability estimate because every result has an exact residual check. `--seconds` defaults to 600 (1–86,400). Ctrl+C, and SIGTERM on Unix, request a cooperative stop. The budget covers native setup and search, with checks between products, row groups and recurrence iterations. Input parsing, individual field operations, final independent verification and output synchronization can extend elapsed time. An unfinished or exhausted computation writes no certificate. A filesystem failure while writing can leave an incomplete output, which verification rejects; preserve it for inspection and use a fresh output path. Linear computation checkpoints are not implemented yet.

## Validation and remaining work

```powershell
python scripts/test_sieve.py --binary ./ecdlp.exe -v
```

Tests check native sparse solves against independent dense BigUint elimination for all 18 subgroup moduli; signed and repeated exponents, transposes, nilpotent and rectangular kernels, isotropic finite-field cases, rejected zero vectors, inconsistent systems, cancellation and deadlines are included. Process tests check a 512-variable system with a known unique solution, independent Python residuals, certificate tampering, immutable outputs and an actual bounded unfinished run. These tests do not benchmark a real filtered NFS relation matrix.

This is a scalar baseline. Block Wiedemann, fast polynomial/approximant-basis algorithms, parallel sparse products, resumable Krylov sequences and measured large-matrix performance remain outstanding. The full native pipeline also still needs polynomial selection, relation sieving/cofactorization, filtering with reconstruction, logarithm normalization, descent, suitable BN/BLS extension-field pairings and independent complete finite-field solves. No state-of-the-art NFS performance is claimed by this component alone.
