# Technical guide

This is the implementation and operations reference for ecdlp-live. Start with the [README walkthrough](../README.md) for the project background and your first solve. The commands here assume a source checkout and run from its root unless stated otherwise.

A **backend** is the part of the program that performs the search. A **kernel** is its inner calculation loop. A **scalar** is the hidden whole number being recovered, and a **point** is a value on the chosen elliptic curve. A **distinguished point** is a search result selected by a fixed rule so workers can store and compare a manageable fraction of their work. These terms are used below to describe performance and checkpoint formats precisely.

- [Supported challenges](#supported-challenges)
- [CPU build](#build)
- [NVIDIA setup and hardware checks](#nvidia-cuda-development)
- [Proof format and submission behavior](#solve-verify-and-submit)
- [Offline and historical solves](#offline-and-historical-solves)
- [CPU backends and limits](#all-curve-backends)
- [80-bit engine and recovery](#ecdlp-80)
- [Tests and measurements](#validation-and-benchmarks)
- [CurveSmash methods and integration status](curvesmash.md)
- [Release process](#releases)
- [Source provenance](#upstream-and-provenance)

## Releases

Version tags such as `v0.1.0` trigger the [tagged release workflow](../.github/workflows/release.yml). A tag must exactly match the package version in both `Cargo.toml` and `Cargo.lock`. Stable and prerelease tags such as `v0.2.0-rc.1` are supported; build metadata in tags is not supported.

The workflow tests and builds CPU and CUDA binaries on Windows x64 and Linux x64. Starting with v0.5.1, macOS is excluded from CI and release builds. It packages each native host binary with the walkthrough, technical/operations guides, public validation reports, public beacon fixture, independent ECDSA audit and source commit information. Archive names include the tag and Rust target triple; CUDA archives also end in `-cuda`. Packaging checks the compiled feature so variants cannot be mislabeled. Windows uses ZIP and Linux uses tar.gz. A combined `SHA256SUMS` file accompanies the downloads. Extract an archive and run `./ecdlp --version` (or `./ecdlp.exe --version` on Windows); replace `./target/release/` in the examples below with `./` when using a release binary. Releases through v0.4.0 use the older filename `ecdlp-participant`; rename it to follow these examples. v0.4.0 includes experimental CUDA archives; v0.2.0 archives contain only the CPU backend.

Publication starts only after every platform passes. Assets are uploaded to a draft, then the complete release is published with the matching `docs/releases/vX.Y.Z.md` notes when present, or generated notes otherwise. Archives include the tracked public release notes and development plan alongside the guides, preserving walkthrough links in development packages without including untracked drafts. Prerelease tags produce GitHub prereleases. Rerunning a failed publish can finish an existing draft; an already published release is never overwritten. The workflow uses the repository's built-in `GITHUB_TOKEN`; no personal token is required. CI runs the same test and static checks on pushes to `main` and pull requests.

To cut a release:

1. Update `[package].version` in `Cargo.toml`, then run `cargo check` to refresh the local package entry in `Cargo.lock`. Add matching release notes under `docs/releases/`, update user-facing guides and check the repository description.
2. Run `python scripts/release.py check --tag vX.Y.Z` (Python 3.11+), `cargo fmt --check`, `cargo test --release --locked`, and `cargo clippy --release --locked --all-targets -- -D warnings`.
3. Commit and push the version change to `main`, and wait for CI to pass.
4. Create and push an annotated tag: `git tag -a vX.Y.Z -m "Release vX.Y.Z"`, then `git push origin vX.Y.Z`.
5. Check the Tagged release workflow and the repository's [Releases](https://github.com/jgajek/ecdlp-live/releases) page. Do not move an existing release tag; use a new version for corrections.

The release scripts can be tested with `python -m unittest discover -s scripts -p 'test_release.py'`. `python scripts/release.py package --tag vX.Y.Z` packages a previously built native binary locally, and `python scripts/release.py checksums dist` hashes the resulting archives. No tag is created or pushed by these helper commands.

## Supported challenges

| Challenge | Backend | Checkpoints |
| --- | --- | --- |
| ECDLP-36, ECDLP-52, ECDLP-64 | Pinned upstream batched negation-map rho | No |
| SS-36, SS-52 | Pinned upstream elliptic-curve rho | No |
| ECDLP-80, ECDLP-96 | Specialized fixed-width Crandall rho | Yes |
| ECCp-109, secp112r1, P-160, P-192 | Native fixed-width batched rho | Yes |
| secp256k1, P-256, P-384 | Native fixed-width batched rho | Yes |
| Ed25519 | Native fixed-width rho through an exact curve conversion | Yes |
| Ed448 (v0.7.5+) | Native fixed-width rho through an exact Edwards-to-Weierstrass conversion | Yes |
| SS-128/192/256, MNT4-126, BN-128, BN254, BLS12-381 | Native fixed-width batched rho | Yes |
| BN-160 (v0.7.92+) | Native protocol with generic CPU rho | Yes |
| Char3-97, Char3-163 (v0.7.94+) | Native QPA with reusable public factor bases; generic CPU rho fallback | Public preparation yes; target descent no |

All 47 current challenges support derivation, recovery attempts, signing, verification and submission. This does not make the larger challenges practical to solve. A complete NFS/TNFS backend is not implemented. The client includes [shared GPU clusters](cluster.md) and [native sieve linear-algebra components](sieve.md); these do not add a complete NFS attack. Fixed-width CPU rho handles most curves; BN-160 and RFC 6509 use generic CPU rho, and FourQ uses a fixed-width generic engine. The characteristic-three curves use the credited [native QPA backend](char3-qpa.md) when built with `char3-qpa` and supplied reusable field logs; generic CPU rho remains a fallback. Native Tate/Fp2 rho covers eleven supersingular curves, including SS-512-Trapdoor. CUDA supports the five ECDLP curves through ECDLP-96, SS-36/52/68, and BN-96. BN-160 has no CUDA or pairing solver, and characteristic-three QPA runs on the CPU rather than CUDA; generic rho is impractical for their 160-, 151- and 259-bit subgroups. The project's SS-128 finite-field estimate does not describe either rho implementation. `curves` reports automatic CPU selection, native/MOV and CUDA availability, automorphism orbit sizes, and a separate unreduced rho work estimate. See the [algorithm and performance guide](solvers.md) for the exact implementation boundaries. Large-curve full solves remain unvalidated.

## Build

The four added curves require v0.6.0 or later; v0.5.1 predates them. See the [new-curve validation record](validation-new-curves.json) for exact coverage and remaining pairing/GPU limits.

Install the [Rust toolchain](https://rustup.rs/). On Windows, the MSVC toolchain also needs the Visual Studio C++ build tools and Windows SDK.

```sh
git clone https://github.com/jgajek/ecdlp-live.git
cd ecdlp-live
cargo build --release --locked
```

The binary is `target/release/ecdlp` on Linux/macOS and `target/release/ecdlp.exe` on Windows. Examples below use PowerShell; omit `.exe` on other platforms. Source builds need a C++14 compiler even for CPU-only binaries, because the native cluster diagnostic executes the shared GPU arithmetic on CPU. Linux commonly supplies this through `build-essential`; macOS uses Xcode Command Line Tools, and Windows uses the Visual Studio C++ tools described above. Ready-made binaries do not need a compiler.

## NVIDIA CUDA (development)

Build the optional native backend on Windows x64 or Linux x86-64:

```powershell
cargo build --release --locked --features cuda
./target/release/ecdlp.exe cuda-check --device 0
./target/release/ecdlp.exe bench-cuda --curve ecdlp-80 --seconds 30 --device 0
./target/release/ecdlp.exe solve --backend cuda --curve ecdlp-80 --handle YOUR_HANDLE --device 0 --max-seconds 86400
```

Use a Turing-or-newer NVIDIA GPU (compute capability 7.5+), the NVIDIA driver, and CUDA 12.x NVRTC runtime libraries. [CUDA Toolkit 12.x](https://developer.nvidia.com/cuda-toolkit-archive) supplies NVRTC and its matching builtins DLL; on Windows put its `bin` directory on `PATH`, and on Linux expose its `lib64` directory through `LD_LIBRARY_PATH`. A smaller Windows option is NVIDIA's official [`nvidia-cuda-nvrtc-cu12` package](https://pypi.org/project/nvidia-cuda-nvrtc-cu12/): extract the Windows wheel, verify its SHA-256 against the package metadata, and prepend its `nvidia/cuda_nvrtc/bin` directory to `PATH` for the client process. The v0.7.9 RTX 4090 validation used version 12.9.86 this way, without installing the full toolkit. The driver must support the runtime's PTX version. No CUDA toolkit is needed to compile the Rust binary: it loads the driver/NVRTC dynamically and embeds its kernel source. NVRTC compiles that source at startup. The ordinary CPU build has no CUDA runtime dependency. `--backend auto` continues to select CPU; CUDA is an explicit choice and failures never silently fall back.

The CUDA engine uses exact three-limb, 32-bit Montgomery arithmetic and 64 r-adding branches. For plain and negation-orbit L2 searches, each CUDA thread processes two batches of eight affine walks by default; `ECDLP_CUDA_WALKS_PER_THREAD=1` selects the previous single-batch kernel. Cubic-orbit and legacy searches retain one batch per thread. `--gpu-threads 32768` (the default) specifies 32,768 walk columns and 262,144 simultaneous walks, independent of CPU `--threads`; the optional ceiling is 131,072 columns. The two-batch kernel uses half as many CUDA threads for the same column count. State arrays are coalesced across neighboring CUDA threads. Launches start at one iteration and adapt to short batches, capped at 32 iterations to reduce Windows display-driver timeout risk. The host collects bounded distinguished-point buffers and retains a map capped by `--max-points` (one million by default, up to four million). Buffer overflow stops with a diagnostic and checkpoint; increase `--dp-bits` before starting a **new** checkpoint. Exceptionally long walks are periodically reseeded to escape cycles. This backend retains full-point walks rather than canonicalizing each step; it may be slower than CPU on small challenges. Measure before choosing a backend.

An opt-in CUDA experiment sets `ECDLP_CUDA_BLOCK_INV=1` for L2 solves. It
shares one field inversion among four lanes in each 128-thread block, so
`--gpu-threads` must be a multiple of 128. It preserves the arithmetic, walk
and checkpoint identity. [Three complete same-walk ECDLP-64 pairs on the RTX
4090](benchmarks/cuda-block-inv-2026-12-24/README.md) reduced compute time
13.4–14.7% against v0.7.94; a matched signed ECDLP-80 pair reduced compute
time 22.0% with identical operations. ECDLP-96 and BN-96 still need complete
signed-solve comparisons. The default remains the ordinary inversion path.

At each distinguished point, the host checks for either the same point or its negative at the same x-coordinate. Opposite-point recovery negates one walk's coefficients modulo the subgroup order and checks the resulting scalar against the original target before signing. The GPU walk and stored point format are unchanged, so old CUDA checkpoints and cluster journals remain compatible; a resumed standalone search also checks pairs already stored in its checkpoint. This adds no per-step device arithmetic or negation-map walk cycles. The larger collision search space is a mathematical opportunity, not a measured complete-solve speedup.

Standalone CUDA solves can opt into `--gpu-kernel legacy` (the default is `l2`). Both kernels use the same walk coefficients, distinguished-point format and checkpoint binding; the alternate selection runs an additional device equivalence check before searching. Saved points remain usable if a stopped run resumes with the other kernel. Never open one checkpoint from two processes at once. A bounded original ECDLP-96 target diagnostic measured about 6.34 versus 6.24 billion sustained operations per second for legacy and L2 respectively on the RTX 4090. Neither run produced a proof, so this is a kernel diagnostic, not a solve-time benchmark or reason to change the default. The shared GPU cluster continues to use L2.

For ECDLP-96 L2 solves, the experimental `ECDLP_CUDA_P96_SPECIAL=1` environment variable compiles a separate CUDA module that uses the exact prime `p=2^96-17` in Montgomery reduction and field subtraction. The host validates that prime and checks the specialized device arithmetic and walk against its independent reference before searching. This changes neither the walk transition nor the distinguished-point format, so a stopped standard L2 search may resume from its checkpoint with the specialized arithmetic using the same target, seed, orbit and DP setting. Keep the standard mode for other curves and for `--gpu-kernel legacy`. The specialized mode has passed differential and RTX 4090 device checks but has no complete original signed solve or measured solve-time advantage yet.

Every CUDA solve first compares device arithmetic, exceptional additions, the production walk kernel, state layout, and atomic output records against CPU reference results. CPU code checks distinguished points' curve membership and validates recovered scalars with `d*G == Q`, then uses the existing signing and proof-verification path. Proofs keep their existing schema; the engine revision identifies CUDA and the `threads` diagnostic records CUDA threads.

CUDA checkpoints are saved every five minutes in a joined background writer and on a normal budget/storage stop to `checkpoints/CURVE-ROUND-cuda.json`. The GPU search continues while a periodic snapshot serializes; an error waits for that writer before releasing the checkpoint lock. Checkpoints bind the engine, curve, target, seed and DP configuration and include a SHA-256 corruption check. Active walks restart with fresh seeds when resuming; previously stored distinguished points remain useful. CUDA checkpoints are separate from CPU checkpoints and cannot be interchanged. Repeat the same command with an explicit `--date` across midnight. A time budget includes setup and is cooperative: in-flight kernels and final checkpoint I/O can exceed it. GPU/driver failures can lose work since the last periodic checkpoint. Keep the workstation awake and use one process per checkpoint. Standalone CUDA solving uses one device. [Cluster workers](cluster.md) can run multiple device streams across multiple hosts; real multi-GPU and multi-machine performance remains unverified.

If Windows temporarily denies replacement of an existing CUDA checkpoint, the writer retries and preserves its fully synced `.cuda.tmp` sidecar. The next resume validates both files against the same target, engine and checksum, then loads the newer snapshot by operations, point count and compute time. An invalid or incomplete sidecar is ignored when the primary checkpoint is valid. Keep both files until a successful resume or a verified replacement; copying only the older primary can discard saved distinguished points.

For ECDLP-96 runs that independently saved the **same signed target** with the same walk engine and seed, `scripts/merge_cuda96_checkpoints.py` can preserve both sets of distinguished points. Stop both solves first and work from copies. The utility checks each source checksum, binding, range, distinguished-point mask, curve membership and duplicate records, then writes a new checkpoint with the smaller DP setting. A separate `scripts/audit_cuda96_checkpoint_sample.py` checks sampled coefficient relations with independent integer point arithmetic. Test the resulting file with the native client using the merged DP setting before replacing any original checkpoint. A mismatched source, repeated work or cross-run collision is rejected; the utility never recovers a logarithm. Cumulative operation and compute counts in a merge are provenance, not a fresh-process benchmark time.

```powershell
python scripts/merge_cuda96_checkpoints.py --out merged.json first-stopped.json second-stopped.json
python scripts/audit_cuda96_checkpoint_sample.py first-stopped.json second-stopped.json merged.json
```

An ECDLP-96 run that reaches its four-million-point cap can continue with a
stronger distinguished-point mask. Stop the solver first, keep the source
checkpoint unchanged, and write a new checkpoint with the CUDA executable:

```powershell
./ecdlp.exe cuda-rebase old-checkpoint.json --out dp30-checkpoint.json --dp-bits 30
python scripts/rebase_cuda96_checkpoint.py old-checkpoint.json --out independent-dp30.json --dp-bits 30
```

The native command verifies the source checksum, target, curve membership,
mask and uniqueness of every point. The independent Python command checks the
same records with separate arithmetic; compare their retained records and
checksums before using the new file. A stronger mask discards points that no
longer qualify, but preserves the operation count and accumulated compute time
as provenance. Resume with the new file and matching `--dp-bits 30`. The
workstation runner can perform this handoff after a storage-cap stop when
`-RebaseBinary` names a build containing `cuda-rebase`; it archives the old
checkpoint before replacing the active one. Neither command is a solve or a
benchmark result.

For a **stopped** ECDLP-96 search, `scripts/run-cuda-96.ps1` accepts a tagged
v0.7.16 CUDA binary and `-GpuKernel legacy`. Its default `l2` setting also
accepts the original tagged v0.7.13 binary; it never adds an unsupported kernel
flag to that release. The new option keeps the same target, seed, DP mask and
checkpoint format. On the RTX 4090, a bounded original signed December 11
ECDLP-96 test saved a v0.7.13 checkpoint with 1,247 points and then resumed it
with the published v0.7.16 legacy kernel to 2,413 points. Native and independent
checkpoint rebasing agreed on all 1,166 points retained at a stronger mask
([validation record](validation-cuda96-kernel-handoff.json)). Neither test
recovered the scalar. The 96-bit campaign used its pinned v0.7.13 binary for
the [completed original signed solve](benchmarks.md#48-bit-cuda-checkpointed-solve).
The short kernel-rate comparison does not establish a full-solve speedup.

Validation covers the shared C++ kernel on CPU against arbitrary-precision arithmetic for all eight source-build curves, a complete 36-bit known-answer recovery, actual NVIDIA NVRTC compilation, and the v0.7.10 RTX 4090 hardware self-test on the original seven CUDA curves. The published v0.7.9 CUDA build also completed six [independently audited original daily solves](benchmarks-2026-12-11-v0.7.9-cuda.md), including ECDLP-80. Version 0.7.11 adds full-point G1 search on `bn-96`; its CPU route offers the six-point quotient. The later opt-in CUDA cubic-orbit route completed an [original signed BN-96 solve](benchmarks/bn96-2026-12-17/README.md) in v0.7.45; full-point BN-96 remains separately unmeasured. To collect a fresh hardware run on a workstation, use:

```powershell
./scripts/test-cuda.ps1 -Binary ./target/release/ecdlp.exe -Seconds 30
```

The packaged script runs the hardware self-tests, then attempts actual December 8, 2026 daily challenges for ECDLP-36/52/64 and SS-36/52 using the included signed beacon and the explicit test handle `CUDA_CHECK`. Each case starts a fresh process and directory. A solve earns a wall time only after its exact curve, handle, beacon, GPU settings and native proof verification pass. Setup, search, signing and proof output are timed together; later verification is separate. An unfinished search has no solve-time field. No submissions occur.

The script saves `results.json`, signed proofs, device information, executable/source identities, logs and any checkpoints under `benchmarks/cuda-workstation`. Independently audit its saved proofs before entering results in the benchmark record; `scripts/publish_cuda_benchmark.py` checks proof identities and hashes, reruns the native verifier and independent Python audit, and copies only complete solves into a public snapshot. Keep the workstation awake and stop other compute jobs. The diagnostics include known-answer arithmetic and state checks; these supply correctness evidence rather than performance timings. Releases through v0.7.0 retained the older synthetic diagnostic loop.

For a Windows RTX 4090 workstation, download the release's `x86_64-pc-windows-msvc-cuda.zip` archive, extract it, and open PowerShell in the extracted folder containing `ecdlp.exe`. Install CUDA Toolkit **12.x** or provide the matching NVRTC runtime libraries as described above, plus a compatible NVIDIA driver; the ready-made executable needs no Rust or C++ compiler. Run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File ./scripts/test-cuda.ps1 -Binary ./ecdlp.exe -Seconds 30
Compress-Archive -Path ./benchmarks/cuda-workstation -DestinationPath ./cuda-workstation-results.zip
```

For a longer actual target, use a fresh output directory and an explicit budget, for example `-Curves ecdlp-80 -Seconds 3600 -OutputDirectory benchmarks/cuda-80`. `-Date` and `-Beacon` can select another signed daily challenge together. Existing output directories are refused. Temporary budget/storage stops preserve checkpoints; unexpected errors stop the collection and preserve the partial report.

Trusted repository pull requests also produce a Windows CUDA candidate artifact in their CI run, with a source record and SHA-256 checksums. This lets the workstation run the same checks before a tagged release. Candidate artifacts are development builds; real GPU results remain necessary for hardware and performance claims.

The execution-policy setting applies to that PowerShell process. The test normally needs a few minutes and stops on the first failed check, preserving its logs. If it fails, the same archive command collects the partial results. Keep the terminal error with those results. For another attempt, choose a fresh `-OutputDirectory`, because the script refuses to overwrite an existing run. Hardware results are required for claims about any other GPU or version.

From source, the additional ignored integration test exercises a GPU known-answer solve:

```powershell
cargo test --release --locked --features cuda cuda::tests::hardware_self_test_and_small_known_answer -- --ignored --exact
```

CI compiles and tests CUDA-feature builds on Windows/Linux without a GPU, including NVRTC compilation. CUDA-feature tests compile the same arithmetic as ordinary C++ for CPU differential checks, so a C++ compiler is needed for that build. Hardware tests are explicitly ignored in hosted CI. The [v0.3.0 development validation report](validation-cuda.json) records its then-pending hardware check; the [v0.7.9 RTX 4090 record](benchmarks-2026-12-11-v0.7.9-cuda.md) supplies current hardware and complete-solve evidence.

## Prepared CUDA small-curve tables

Version 0.7.12 adds the experimental `cuda-bsgs` command for ECDLP-36/52 and SS-36/52. It builds a process-local table from the public generator, then reads and verifies the signed beacon before deriving the original daily target. It saves a verified participant proof and never submits. Reuse one table across different signed daily targets:

```powershell
./ecdlp.exe cuda-bsgs --curve ecdlp-52 --handle YOUR_HANDLE --beacon-series fixtures/beacon-2026-12-09.json fixtures/beacon-2026-12-10.json fixtures/beacon-2026-12-11.json --out-dir bsgs-series
```

For a single current-day proof, omit `--beacon-series` and `--out-dir`; `--date`, `--beacon` and `--out` retain explicit single-case control. The default baby exponent is 17 on 36-bit curves and 27 on 52-bit curves. `--baby-bits` changes the bounded table geometry; unsupported curves or excessive giant counts fail before allocation. A 52-bit table uses 3 GiB for full-width keys and indices at half load. No disk cache is trusted or loaded. The GPU uses bounded launches and probe limits; independent CPU scalar verification precedes signing.

`preparation_seconds` reports fixed public preparation. `online_complete_seconds` is a contiguous beacon-read-through-durable-proof interval after preparation. Fresh-process and prepared measurements are separate in the [benchmark comparison](benchmarks.md). For conditional midnight submissions, use the explicit [record sprint](record-sprint.md) GPU options. Ordinary `solve --backend cuda`, daily CUDA profiles and cluster workers continue to use the existing rho engine.

Version 0.7.13 also added `cuda-precomputed` for the four curves supported by `cuda-bsgs` plus `ecdlp-64`; v0.7.19 added `ss-68`. It walks from public generator points before the target is known and stores distinguished endpoints in a GPU hash table. After the signed beacon arrives, target walks look for those endpoints. Every candidate is checked by original-group scalar multiplication on the CPU before signing; equal fingerprint collisions remain in the probe chain until checked. Tagged v0.7.23 can save and reload its public table across launches.

```powershell
./ecdlp.exe cuda-precomputed --curve ecdlp-64 --handle YOUR_HANDLE --table-bits 29 --dp-bits 9 --gpu-threads 32768 --beacon-series fixtures/beacon-2026-12-09.json fixtures/beacon-2026-12-10.json fixtures/beacon-2026-12-11.json --out-dir precomputed-series
```

At `--table-bits 29`, the released 96-bit-row ECDLP-64 table uses 16 GiB for its hash keys and scalar values; compact-table builds use 12 GiB. The original preparation took about a minute on the RTX 4090. The [three independently audited original 64-bit solves](benchmarks/precomp-64-2026-12-11/audited-results.json) had a 93.686 ms median complete online interval. The same native engine also completed and independently verified [twelve original signed 36/52-bit solves](benchmarks/precomp-small-2026-12-11/audited-results.json); the [benchmark table](benchmarks.md#prepared-cuda-fixed-generator-search) compares their measured medians with BSGS. This command saves proofs without submitting. For an eligible midnight attempt, use the separately documented `record-sprint --cuda-precomputed-64` mode.

The tagged v0.7.22 `cuda-precomputed` engine admits `ecdlp-80`. GPU endpoints and collision candidates retain all three 32-bit coefficient limbs, and the CPU checks the recovered scalar in the original group. Its default 2²⁹-endpoint table uses about 16 GiB for keys and coefficients, with DP12, a 1,800-second public build budget and a 1,800-second online budget. A [bounded RTX 4090 check](validation-precomp80.json) exercised construction, sampled row verification, target initialization and the search kernel; it intentionally stopped before finding the signed 80-bit target. The existing 36-bit path completed a signed proof with the same candidate binary and passed native and independent checks. A later [complete signed December 14 solve](benchmarks/record-sprint-2026-12-14/audited-results.json) used the released v0.7.22 binary, passed native and independent audits, and was accepted as site proof #3304. It took 344.075 seconds to build the public table and 56.979 seconds from signed beacon to saved proof; the separate site arrival clock was 1,302.529 seconds. One solve does not establish a median.

Starting with v0.7.23, builds can pass `--table-cache PATH` to reuse the public generator table across launches. With no file at that path, the command builds the table and publishes an integrity-checked snapshot; with an existing file, it loads only after checking the curve, group parameters, generator, jump table, GPU walk source, table geometry, exact length and SHA-256 digest. A mismatch fails closed instead of silently rebuilding. The client checks sampled GPU rows against the original curve on the CPU, and every recovered scalar still receives the original-curve check. An ECDLP-80 table occupies about 16 GiB on disk as well as on the GPU. Loading, hashing and copying it are public preparation costs, not online solve time. The cache path is opt-in. An [RTX 4090 control](validation-precomp-cache.json) completed two signed historical ECDLP-36 solves in fresh processes, loading the saved table in the second and rejecting a corrupted copy. A [full-size ECDLP-80 validation](validation-precomp80-cache-2026-12-14.json) built a 17,179,869,268-byte cache, then loaded it in 30.424 seconds in a fresh process and completed an independently audited signed proof in another 56.775 seconds. Both processes solved the same target, so this validates full-size cache correctness and reload behavior rather than an independent-target speedup.

Starting with v0.7.41, cache format v3 compiles the precomputation kernel in its own CUDA module. Its cache identity hashes the canonical public-walk source, along with the curve, generator, jump table and table geometry. Arithmetic-only variants that preserve that walk intentionally share the canonical identity after device parity checks; changes to the separate BSGS and L2 kernels also leave a public table reusable. The format change invalidates v2 cache files once; rebuild them with the new binary before relying on a prepared midnight run. A cache mismatch remains an error, and signed results still undergo original-curve verification. An [RTX 4090 validation](benchmarks/precomp-cache-v3-2026-12-16/validation.json) built and reloaded a v3 table in separate processes, produced a signed proof from each, and passed native and independent ECDSA checks; its historical 36-bit target was a correctness control while another search occupied the GPU, not a performance benchmark.

Compact-table builds store ECDLP-64 coefficients in two 32-bit words, as the subgroup order fits in 64 bits. This saves 2 GiB for a 2²⁸-endpoint table, with [seven complete signed comparison pairs](benchmarks/cuda64-compact-2026-12-20/README.md). The cache identity includes row width, so a cache built by an older three-word ECDLP-64 binary fails validation in the compact build. Give the compact build a new cache path and rebuild the public table before a scheduled sprint.

Starting with v0.7.42, `cuda-prepare-table` performs public preparation without a beacon, handle or proof search. Point it at the same `--table-cache` path that a later `cuda-precomputed` or daily prepared job will use:

```powershell
./ecdlp.exe cuda-prepare-table --curve ecdlp-80 --table-bits 29 --dp-bits 12 --build-seconds 1800 --table-cache public-tables/ecdlp-80-v3.bin
```

The command builds a missing table and reads the published file back through identity, geometry, SHA-256 and sampled-row checks before reporting success. If the file already exists, it verifies and loads it. A wrong or damaged cache fails instead of being silently rebuilt. GPU memory and disk space must both hold the table. Public preparation should finish before the signed target arrives; the command never submits a proof.

The released fixed-generator route also admits `ecdlp-96`. Its default geometry is a 2²⁹-endpoint, 16 GiB GPU table with DP20. This is an **experimental option without a completed signed ECDLP-96 solve or a measured speedup**. It requires `--table-cache`; allow roughly 64 GiB of free disk space for two alternating 16 GiB partial snapshots, a temporary full-table file and the final 16 GiB cache. On the reference workstation, use D: or G:, not the nearly full C: volume. For example:

```powershell
./ecdlp.exe cuda-prepare-table --curve ecdlp-96 --table-cache D:\ecdlp-public\ecdlp-96-dp20.bin --build-seconds 86400
```

An ECDLP-96 build saves a partial table and live walk states every hour and at its build budget. Repeating the same command with the same geometry and GPU thread count verifies the newest intact pair and resumes it; a torn newer pair leaves the older pair available. The complete table is published only after reaching its endpoint goal and checking sampled rows against the original curve. Partial checkpoint files are never treated as a ready table; `cuda-precomputed --curve ecdlp-96` refuses a target run until the complete cache file exists. Use `cuda-prepare-table` to resume construction before the signed round. A bad cache identity or damaged state fails instead of silently discarding work. Keep the geometry, GPU thread count and underlying walk/source version fixed throughout a build. The 24-hour command budget is per invocation, not a guarantee that preparation will finish in one day. Public preparation may take weeks and must be measured separately from any eventual signed target solve. The [RTX 4090 recovery control](validation-precomp-resume-2026-12-23/README.md) exercised alternate snapshots at full 16 GiB table size, a damaged-newer-state fallback, sampled ECDLP-96 rows, and a signed ECDLP-36 proof from a recovered table; it does not establish an ECDLP-96 solve time.

CUDA builds from v0.7.90 can set `ECDLP_CUDA_P96_SPECIAL=1` for `cuda-prepare-table` and `cuda-precomputed` on ECDLP-96. This selects the exact `p=2^96-17` reducer used by the opt-in L2 rho walk. The client checks the prime and device arithmetic before use. The public walk, cache identity and partial-checkpoint format remain the same, so a verified table can be loaded by either arithmetic variant. Run `powershell -File scripts/test_cuda_p96_precomp_special.ps1 -Binary PATH-TO-CUDA-EXE` on an NVIDIA Windows machine to build two tiny disposable tables and check both cross-variant reloads. The [RTX 4090 control](validation-p96-special-2026-12-23/README.md) also recovered and advanced the full-size generic checkpoint under the specialized kernel. This is not a signed solve or evidence of an online speedup; retain the standard route until complete signed solves establish one.

The experimental `ECDLP_CUDA_PRECOMP_BLOCK_INV=1` mode shares one inversion across four GPU threads when building or searching a public table. Use a GPU thread count divisible by 128. It leaves the canonical walk and cache identity unchanged, so a verified partial table can resume under either inversion mode. The RTX 4090 device test replays ordinary and exceptional ECDLP-36/96 walks against independent CPU point arithmetic with both generic and specialized P96 field reduction. A [same-target signed ECDLP-36 control](validation-precomp-block-inv-2026-12-25/README.md) built a public table in the ordinary mode, reloaded it in the cooperative mode without changing its hash, and passed native and independent proof checks in both modes. Keep this mode opt-in until full-size public-build measurements and practical signed solves establish its benefit.

Version 0.7.92 changed the precomputation source bytes as part of its arithmetic optimization, so its source-bound cache identity differs from v0.7.90 even though the public walk is mathematically the same. Version 0.7.93 accepts the exact older Linux and Windows identities after checking the curve, geometry and full table or partial-state checksum. It writes new partial snapshots with the current identity and retains the old alternating slot until the new snapshot is complete. The [isolated RTX 4090 migration controls](validation-precomp-v90-compat-2026-12-24/README.md) cover complete-cache loading, partial resume and damaged-newer-state fallback. Keep an existing large precompute worker on its previous executable until the new release is tested against that cache under a guarded handoff.

Version 0.7.43 and later accept `--table-fill-percent 50..75` on `cuda-prepare-table` and `cuda-precomputed`. The default 50 preserves existing v3 caches and behavior. At 75, the ECDLP-80 table stores 805,306,368 public endpoints instead of 536,870,912 in the same 1,073,741,824 slots and roughly 16 GiB of GPU memory. The changed goal has a different cache identity, so choose a different cache path and complete its longer public build before the beacon. Higher occupancy also lengthens hash probes. A [complete signed ECDLP-80 solve](benchmarks/daily-2026-12-16/ecdlp-80-precomputed-fill75.json) took 310.295 seconds online with 75% fill versus 943.019 seconds with 50% fill on the same target, but each was one stochastic run under concurrent GPU load. This observation is insufficient to establish a reliable speedup or change the default. The daily prepared-job object accepts the same optional `"table_fill_percent": 75` field.

On the RTX 4090 workstation, `scripts/install-workstation-precompute-p96.ps1` can register `scripts/workstation-precompute-p96.ps1` as a daily SYSTEM task. Supply the released CUDA binary, the submitting daily configuration, the NVRTC directory and a cache on a volume with at least 80 GiB free; run the installer with `-PlanOnly` first. The worker waits until that day's signed ECDLP-96 attempt has stopped or submitted and released its proof lock, and requires at least 20,000 MiB free GPU memory before it starts. With a v0.7.90 or newer binary, the worker opts into the validated P96 arithmetic for public preparation; `-GenericArithmetic` selects the original reducer. It uses the safe window until the sprint cutoff, reserves ten minutes for the final checksummed snapshot, preserves a partial table when its time budget ends, and has a hard stop at 23:40 UTC before the 23:55 UTC sprint. `-MaxBuildSeconds` can impose a shorter operational limit. The task starts checking at 11:30 local time and logs its decisions to `ecdlp-96-scheduler-YYYY-MM-DD.log` beside the cache. This is public preparation, not a benchmark or a claim of faster ECDLP-96 solves; compare complete signed online solves only after the full table is verified.

After the complete table is published, `scripts/install-workstation-p96-postbuild.ps1` can install a separate daily task to use it on the current signed ECDLP-96 target. Pass `-WorkerScript scripts/workstation-p96-postbuild.ps1`, the same CUDA `-Binary`, submitting `-TemplateConfig`, `-TableCache` and `-NvrtcBin`, plus a durable `-Root`. Inspect `-PlanOnly` first; `-StartNow` starts the watcher immediately when a builder is live or the table is ready. The installed SYSTEM task also starts at 01:00 local time, catches missed triggers and ignores duplicate starts. It waits for the builder to exit, checks the published cache length and at least 20,000 MiB of free GPU memory, and gives the native daily runner the remaining time through 23:40 UTC. The native solver checks the full table identity and hash, verifies the signed beacon and recovered proof, then submits and saves the receipt. If submission is temporarily unavailable, the watcher retries the saved proof without rerunning the search. Its per-day configuration and logs live beneath `-Root`; the original daily profile is left untouched. A partial table never starts a target search, and this task does not claim a P96 result until the saved native state contains an accepted receipt.

When the daily profile also attempts BN-96, the public-table builder otherwise overlaps that GPU search. For a new task, pass `-SerialBn96FromUtcDate YYYY-MM-DD` to the installer to make the worker wait for **both** signed GPU jobs starting on that UTC date. It accepts a verified proof awaiting submission, or a stopped job whose full budget was used, only after its proof lock is released. This date gate permits a future cutover without changing a currently running round. Give BN-96 a shorter `curve_max_seconds` budget if its existing budget would consume the whole table-build window; for example, 14,400 seconds reserves about three hours of public preparation after a 16-hour ECDLP-96 allocation and four hours of BN-96. The worker still checks free GPU memory and its cutoff before starting. The installer deliberately refuses to replace a differing existing task; back up and update that task's action separately. December 24 workstation logs show substantial GPU contention while the two processes overlapped, but the proposed serial allocation has not yet produced a completed signed BN-96 or prepared ECDLP-96 solve. Keep such operational rates separate from the complete-solve benchmark table.

With a CUDA build that supports cooperative public-table inversion, optional `-AutoTuneBlockInverse` spends a bounded first idle window on four small same-geometry builds in ordinary/cooperative/cooperative/ordinary order. Each built cache is reloaded under the opposite mode; later days reuse the saved comparison only if its binary identity, geometry and cache hashes still match. The worker selects cooperative inversion only if its mean table-build time is at least 5% lower; a missing, invalid or failed comparison falls back to ordinary inversion without discarding the resumable full table. This is a preparation diagnostic, not a completed curve-solve benchmark.

## Solve, verify and submit

```powershell
./target/release/ecdlp.exe solve --curve ecdlp-52 --handle YOUR_HANDLE
```

The solver fetches today's **UTC** drand quicknet anchor, verifies its BLS12-381 signature against a pinned public key, and checks that randomness equals SHA-256(signature). It derives the challenge using the project's RFC 9380 mapping, recovers a scalar, checks `d*G == Q`, signs the canonical handle-bound message, verifies the signature, and saves a self-contained JSON proof in `proofs/`.

The recovered scalar is never printed or saved. Each proof contains the signed beacon, public key, handle, canonical message, and signature. Its performance fields are diagnostic metadata, not authenticated attestations.

Use the path printed by `solve`:

```powershell
./target/release/ecdlp.exe verify proofs/PROOF_FILE.json
./target/release/ecdlp.exe submit proofs/PROOF_FILE.json
```

`solve` saves locally. Only `submit` posts to the public leaderboard, after repeating local verification. Submission uses the fixed destination `https://ecdlp.live/api/submissions`, with redirects disabled. A timeout can leave the submission outcome unknown: check the leaderboard before retrying the same proof. HTTP 409 is reported as an error and can indicate an already recorded handle or nonce.

Handles must contain 1–15 ASCII letters, digits, or underscores. Proof files are never overwritten; choose another path with `--out` if needed. An interrupted file write can leave an incomplete file, which verification rejects. Network requests have timeouts, and proof/beacon JSON inputs are limited to 64 KiB.

All available logical CPUs are used by default. Override with `--threads 16` to control CPU use. Solve times are probabilistic.

## Offline and historical solves

A complete signed beacon is required; unauthenticated randomness is not accepted. A public December 6, 2026 fixture is included:

```powershell
./target/release/ecdlp.exe solve --curve ecdlp-36 --handle YOUR_HANDLE --date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json
```

The date must match the signed beacon's daily anchor round.

## All-curve backends

```powershell
./target/release/ecdlp.exe curves
./target/release/ecdlp.exe solve --curve ecdlp-96 --handle YOUR_HANDLE --max-seconds 60
./target/release/ecdlp.exe solve --curve p256 --handle YOUR_HANDLE --threads 2 --max-seconds 60 --max-points 100000
./target/release/ecdlp.exe bench-kernel --curve ed25519 --seconds 10 --threads 2
```

Automatic selection preserves the fast upstream small-curve kernels and uses specialized half-width-limb Crandall arithmetic for 80 and 96 bits. Their common implementation lives in `src/word_backend.rs`; the 80-bit instance preserves the v0.1.0 checkpoint format and transition function. The 96-bit curve uses `p = 2^96 - 17` and its own checkpoint magic. Neither path uses arbitrary-precision arithmetic in its walk kernel.

For `p = 2^bits - c`, the word multiplier folds the high product limbs using `2^bits ≡ c (mod p)`. For the 80- and 96-bit offsets, two folds leave a value below `2p`, so one conditional subtraction gives the canonical field element. A compile-time bound checks that condition for both curve instances. The [complete signed ECDLP-80 comparison](benchmarks/cpu80-twofold-2026-12-18/README.md) measured this reduction with 256-step batches; the current 512-step combination and ECDLP-96 have not yet had complete signed speed comparisons.

Other automatic routes use the native engine where a prime-field Weierstrass representation is available: fixed-width Montgomery arithmetic, batched affine additions, verified negation/cubic automorphism orbits and cycle countermeasures. Ed448 is mapped exactly from its Edwards model to a seven-limb Weierstrass model; signed answers are still checked on the original Edwards curve. FourQ remains on the generic GF(p²) backend, but its affine walk uses fixed-width arithmetic for p=2^127−1 and shares one extension-field inversion across each 64-point main batch and another across any corrective doubles. Its default walk identifies a point with its negative and detects short cycles; --orbit none retains the original unquotiented walk with a separate checkpoint format. Subgroup validation and final original-group verification remain in place. `--backend native` selects the fixed-width engine explicitly except on FourQ. `--orbit none`, `negation`, or `endomorphism` selects its quotient; endomorphism is the default, falling back to negation on curves without the verified cubic map. This choice is configurable because quotient overhead can offset the reduced search space. `--backend mov` selects the native Tate-pairing/Fp2 engine on SS-36/52/128/192/256/320/384/512; it does not select NFS.

The Ed448 conversion uses the [twisted Edwards birational map](https://cr.yp.to/newelliptic/twisted-20080313.pdf): for `a=1` and `d=-39081`, set `A=2(a+d)/(a-d)`, `B=4/(a-d)`, `u=(1+y)/(1-y)` and `v=u/x`, then remove the quadratic term from `Bv²=u³+Au²+u`. This is a direct map of the [RFC 7748 Ed448 curve](https://www.rfc-editor.org/rfc/rfc7748.html#section-4.2), not the separate 4-isogeny to Curve448. The independent fixture checks the published base point, its double and the mapped Weierstrass equation.

Native solves share the time and point caps below. Checkpoints use a separate checksummed JSON schema, bind the orbit and curve representation as well as the target, and reject duplicate, noncanonical, off-curve and out-of-range records. Default DP bits are 6/12/16/22/30 for subgroup widths up to 36/52/64/80/greater bits. Large searches can exhaust the point cap before finding a collision; a larger DP interval does not make an infeasible curve practical. Existing reference, Crandall and CUDA checkpoints cannot be loaded into the native engine. Resumed active walks start fresh.

To continue a larger-curve search started with v0.3.0's automatic backend, explicitly select `--backend generic` and its original checkpoint. The new automatic route uses a different checkpoint path and does not migrate old reference checkpoints.

The generic backend uses 64 affine walks per batch and one modular inversion per Weierstrass batch. FourQ converts validated points to 127-bit field words at the batch boundary, uses exact Mersenne reduction and three base-field products per GF(p²) product, and shares one extension-field inversion across all 128 addition denominators. Zero denominators fall back to the pinned core's complete addition. Projective scalar multiplication accelerates setup and candidate validation. Ed25519 retains native Edwards arithmetic rather than converting curve models. Coefficients are sampled across the full subgroup order; recovered scalars are checked against the target before signing. Use `--backend generic` to exercise this backend on any challenge, including the small curves.

Generic solves default to 24 hours and one million stored distinguished points. `--max-seconds` and `--max-points` stop the attempt and preserve a checkpoint when reached. The time limit is cooperative and can be exceeded by setup, an in-flight batch or checkpoint I/O. Point limits count records, not bytes. Generic checkpoints include a SHA-256 corruption check and bind the engine, curve, target, seed and DP configuration. They are separate from the specialized binary checkpoints and are not interchangeable. Repeating the same command resumes; interrupted workers restart their active walks. Never run two processes against one checkpoint file.

`bench-kernel` measures a bounded kernel run for every curve; it is not a claim of a full large-curve solve. For 80/96 bits it selects the specialized kernel; for the other curves it measures the generic reference backend. The older `bench` command retains complete known-answer small-curve trials.

`bench-native --curve secp256k1 --threads 1 --seconds 10 --orbit endomorphism` measures the native route; add `--mov` for a supersingular pairing image. Report raw throughput together with orbit size and cycle counters, rather than treating operation counts across different quotients as equivalent. These tests use synthetic known targets, check every recovered answer and never submit.

## ECDLP-80

For configurable participation at every UTC midnight, see the [daily runner and native startup scheduling guide](daily.md). Daily budgets survive restarts, automatic submission is opt-in, and saved proofs are reused. Standalone `solve` commands and daily children acquire operating-system locks on their proof and checkpoint files. Lock files remain on disk after exit; the kernel lock, rather than file existence or a PID, establishes ownership. Sidecar names append to the complete filename so checkpoints with different extensions cannot collide while saving.

```powershell
./target/release/ecdlp.exe solve --curve ecdlp-80 --handle YOUR_HANDLE --threads 22 --max-seconds 86400
```

The engine uses exact 40-bit limb products reduced modulo `p = 2^80 - 65`, 512 affine walks per thread, batch inversion, 64 deterministic r-adding branches, and 64 distinguished-point shards. It retains full points without a negation map.

An experimental `--backend word-negation` mode is available for ECDLP-80 and ECDLP-96. It searches sign-equivalence classes, canonicalizes each walk point, and periodically escapes detected even cycles of lengths 2 through 12 by doubling a shared representative. Escape doublings share one batch inversion. The automatic walk and its checkpoint format remain unchanged; the negation mode uses a distinct magic and defaults to `checkpoints/CURVE-ROUND-neg.bin`. Starting in v0.7.6, the experimental mode keeps its eight-step two-cycle check, checks rarer four-through-twelve cycles every 128 steps, and reuses the worker's escape scratch buffer. Its v2 checkpoint magic rejects earlier negation-mode checkpoints because the transition schedule changed. The cycle treatment follows [Bernstein, Lange and Schwabe's negation-map analysis](https://iacr.org/archive/pkc2011/65710132/65710132.pdf). This mode is not the automatic choice until completed daily-curve solves establish its wall-time benefit on this machine.

```powershell
./target/release/ecdlp.exe solve --backend word-negation --curve ecdlp-80 --handle YOUR_HANDLE --threads 22 --max-seconds 3600
```

The opt-in `--backend word-seeded` mode uses the same 80/96-bit point arithmetic and unquotiented walk as `auto`, but carries only each walk's initial coefficients and its length. At a distinguished point it saves those seed values and starts a new walk. On a collision it replays both paths, reconstructs their coefficients, checks the exact endpoints and verifies the recovered scalar on the original curve. This follows the coefficient-elimination method described by [Bernstein, Lange and Schwabe](https://cr.yp.to/elliptic/negation-20110102.pdf#page=4). Replay is rare but can add latency when a collision is found. Seeded checkpoints use a distinct format and default to `checkpoints/CURVE-ROUND-seeded.bin`; they do not replace or load automatic checkpoints. The mode is experimental until complete daily-curve solves establish its end-to-end wall time.

```powershell
./target/release/ecdlp.exe solve --backend word-seeded --curve ecdlp-80 --handle YOUR_HANDLE --threads 22 --max-seconds 3600
```

The default budget is **24 hours per invocation**. Distinguished points are saved every five minutes and at budget expiration to `checkpoints/ecdlp-80-ROUND.bin`. Repeat the command with the same date, checkpoint and `--dp-bits` to resume. Use an explicit date for a historical run or a resume across UTC midnight. The checkpoint binds the public-key target, branch seed and distinguished-point setting. Cumulative operation counts and compute time survive resume; active walks restart. Abrupt interruption can lose up to five minutes of newly collected points.

Use `--checkpoint PATH` for a custom checkpoint. Do not run multiple solvers against the same checkpoint file. Budget expiration saves the checkpoint and exits with a nonzero status. The optimized small-curve runs do not implement checkpointing or a time limit; select `--backend generic` for a bounded, checkpointed small-curve attempt. There is no hard memory limit. The computer must remain awake for work to progress.

The optional PowerShell runner is bound to the included historical fixture:

```powershell
./scripts/run-80.ps1 -Handle YOUR_HANDLE -Threads 22 -MaxSeconds 86400
```

It writes lifecycle status under `runs/`; output and error streams can be redirected by the caller. It does not submit a completed proof automatically.

## Validation and benchmarks

```powershell
cargo fmt --check
cargo test --release --locked
cargo clippy --release --locked -- -D warnings
python scripts/benchmark_cpu.py run --binary ./target/release/ecdlp.exe --threads 22 --seconds 180 --out benchmarks/my-actual-solves
python scripts/audit_ecdsa.py proofs/PROOF_FILE.json
```

The [running benchmark record](benchmarks.md) uses completed actual daily curve solves, with native and independent proof verification. The legacy `bench`, `bench-native`, `bench80`, `bench-kernel` and `bench-cuda` commands remain engineering diagnostics for known targets or bounded kernels; their rates do not enter that record. Multithread scheduling and random walks affect complete solve times. `--dp-bits` accepts 1–30; compare complete actual solves before changing defaults.

Tests cover a published live proof, tampered signatures/messages/keys/handles/beacons, invalid dates and rounds, file overwrite protection, bounded inputs, and the required handle. The 80-bit field and scalar arithmetic are checked against `num-bigint`, point multiplication against upstream's BigUint implementation, and batched walk coefficients against the curve equation. Additional checks cover exceptional additions, both collision signs, and checkpoint round trips. The participant suite also covers all 22 generators and daily targets, native RustCrypto/BLS parameter comparisons, unreduced subgroup checks, generic collision recovery across every group, an end-to-end generic 36-bit solve, and checkpoint limits, resume and corruption rejection.

The Python auditor independently checks low-s P1363 ECDSA and curve/subgroup membership for the curves in its parameter table, including all eight source-build CUDA curves. It does **not** verify BLS or rederive the public key with hash-to-curve; use it alongside the Rust verifier.

Current laptop solve times, the exact build, signed proofs and historical completed ECDLP-80 evidence are in the [actual-solve record](benchmarks.md) and the README's current benchmarks section. Historical engineering checks remain in [initial validation](validation.json), [80-bit validation](validation-80.json), and [all-curve validation](validation-all-curves.json); their kernel rates and projections are excluded from current benchmark comparisons.

## Upstream and provenance

This is a separate participation tool built on [grittygrease/ecdlp.live](https://github.com/grittygrease/ecdlp.live). Version 0.7.10 pins its 40-curve core to commit [`6d691ecc98348acac60a550ab3cf5074d915ec5c`](https://github.com/grittygrease/ecdlp.live/tree/6d691ecc98348acac60a550ab3cf5074d915ec5c); v0.7.18 through v0.7.23 pin the 42-curve core at [`07a74e0560607149c665a9707ae038b182574a82`](https://github.com/grittygrease/ecdlp.live/tree/07a74e0560607149c665a9707ae038b182574a82). v0.7.3 pinned the earlier 34-curve core at `3e1f6a9502b158ffc70f473015a696bc81f25c2f`. Cargo.lock pins transitive dependencies. See [current curve support](solvers.md#current-curve-catalog) for CPU routes and unfinished pairing methods.

Current source pins upstream-authored `ecdlp-core` commit `77f8b5008cb0033b19a9010e918e006e66f4d178` through the [public `clfs/ecdlp.live` archive](https://github.com/clfs/ecdlp.live/commit/77f8b5008cb0033b19a9010e918e006e66f4d178), because the original GitHub repository was unavailable to fresh CI builds on December 25, 2026. The Git commit remains identical; this changes only its fetch location. CI still depends on a public Git host for this core.

- Upstream `ecdlp-core` supplies small-curve solving, challenge derivation, deterministic signing, and signature verification.
- `src/protocol.rs` adapts beacon verification from the earlier pinned native solver CLI; beacon and proof compatibility are checked against saved project proofs.
- `src/word_backend.rs`, instantiated by `src/wide.rs` and `src/wide96.rs`, implements the specialized 80/96-bit arithmetic and walk engines.
- `src/general.rs` supplies the all-curve generic backend and native Edwards adapter.
- `src/fixed.rs`, `src/native_model.rs`, and `src/native.rs` supply fixed-width arithmetic, exact model conversion, verified automorphisms, and parallel native rho.
- `src/pairing.rs` supplies the native supersingular Tate reduction; its logarithm search is rho, not NFS.
- `src/cuda.rs` and `src/cuda_kernel.cu` supply the optional NVIDIA backend, with the shared C++ arithmetic tested through `src/cuda_host_test.cpp`.

Release builds use optimization level 3, thin LTO, and one codegen unit. Original
work in this repository is licensed under [MIT](../LICENSE). The pinned upstream
repository had no LICENSE file or `ecdlp-core` license declaration at the
inspected revision. This repository's MIT grant does not cover that dependency
or the upstream code adapted in `src/protocol.rs`. Redistribution of builds that
include those portions depends on obtaining applicable upstream rights.

Local proofs, logs, checkpoints, binaries, raw benchmark output, and the downloaded upstream checkout are excluded from Git.
