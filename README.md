# ecdlp-live

A native Rust CPU participant for [ecdlp.live](https://ecdlp.live/how-it-works), with verified challenge derivation, multicore Pollard rho, saved signature proofs, and an experimental checkpoint-enabled ECDLP-80 backend.

Every solve requires an explicit `--handle`. There is no default competitor identity.

## Releases

Version tags such as `v0.1.0` trigger the [tagged release workflow](.github/workflows/release.yml). A tag must exactly match the package version in both `Cargo.toml` and `Cargo.lock`. Stable and prerelease tags such as `v0.2.0-rc.1` are supported; build metadata in tags is not supported.

The workflow tests and builds on Linux, Windows and macOS. It packages each native host binary with the README, public beacon fixture, independent ECDSA audit and source commit information. Archive names include the tag and Rust target triple; Windows uses ZIP and the other platforms use tar.gz. A combined `SHA256SUMS` file accompanies the downloads. Extract an archive and run `./ecdlp-participant --version` (or `./ecdlp-participant.exe --version` on Windows); replace `./target/release/` in the examples below with `./` when using a release binary.

Publication starts only after every platform passes. Assets are uploaded to a draft, then the complete release is published with generated notes. Prerelease tags produce GitHub prereleases. Rerunning a failed publish can finish an existing draft; an already published release is never overwritten. The workflow uses the repository's built-in `GITHUB_TOKEN`; no personal token is required. CI runs the same test and static checks on pushes to `main` and pull requests.

To cut a release:

1. Update `[package].version` in `Cargo.toml`, then run `cargo check` to refresh the local package entry in `Cargo.lock`.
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
| ECDLP-80 | Local 80-bit batched r-adding rho | Yes |

The SS curves currently use rho rather than a pairing/MOV solver. Larger challenges are not supported. The 80-bit backend has passed arithmetic and invariant tests and a kernel benchmark; it has not yet completed a full 80-bit challenge solve.

## Build

Install the [Rust toolchain](https://rustup.rs/). On Windows, the MSVC toolchain also needs the Visual Studio C++ build tools and Windows SDK.

```sh
git clone https://github.com/jgajek/ecdlp-live.git
cd ecdlp-live
cargo build --release --locked
```

The binary is `target/release/ecdlp-participant` on Linux/macOS and `target/release/ecdlp-participant.exe` on Windows. Examples below use PowerShell; omit `.exe` on other platforms.

## Solve, verify and submit

```powershell
./target/release/ecdlp-participant.exe solve --curve ecdlp-52 --handle YOUR_HANDLE
```

The solver fetches today's **UTC** drand quicknet anchor, verifies its BLS12-381 signature against a pinned public key, and checks that randomness equals SHA-256(signature). It derives the challenge using the project's RFC 9380 mapping, recovers a scalar, checks `d*G == Q`, signs the canonical handle-bound message, verifies the signature, and saves a self-contained JSON proof in `proofs/`.

The recovered scalar is never printed or saved. Each proof contains the signed beacon, public key, handle, canonical message, and signature. Its performance fields are diagnostic metadata, not authenticated attestations.

Use the path printed by `solve`:

```powershell
./target/release/ecdlp-participant.exe verify proofs/PROOF_FILE.json
./target/release/ecdlp-participant.exe submit proofs/PROOF_FILE.json
```

`solve` saves locally. Only `submit` posts to the public leaderboard, after repeating local verification. Submission uses the fixed destination `https://ecdlp.live/api/submissions`, with redirects disabled. A timeout can leave the submission outcome unknown: check the leaderboard before retrying the same proof. HTTP 409 is reported as an error and can indicate an already recorded handle or nonce.

Handles must contain 1–15 ASCII letters, digits, or underscores. Proof files are never overwritten; choose another path with `--out` if needed. An interrupted file write can leave an incomplete file, which verification rejects. Network requests have timeouts, and proof/beacon JSON inputs are limited to 64 KiB.

All available logical CPUs are used by default. Override with `--threads 16` to control CPU use. Solve times are probabilistic.

## Offline and historical solves

A complete signed beacon is required; unauthenticated randomness is not accepted. A public December 6, 2026 fixture is included:

```powershell
./target/release/ecdlp-participant.exe solve --curve ecdlp-36 --handle YOUR_HANDLE --date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json
```

The date must match the signed beacon's daily anchor round.

## ECDLP-80

```powershell
./target/release/ecdlp-participant.exe solve --curve ecdlp-80 --handle YOUR_HANDLE --threads 22 --max-seconds 86400
```

The engine uses exact 40-bit limb products reduced modulo `p = 2^80 - 65`, 128 affine walks per thread, batch inversion, 64 deterministic r-adding branches, and 64 distinguished-point shards. It retains full points without a negation map.

The default budget is **24 hours per invocation**. Distinguished points are saved every five minutes and at budget expiration to `checkpoints/ecdlp-80-ROUND.bin`. Repeat the command with the same date, checkpoint and `--dp-bits` to resume. Use an explicit date for a historical run or a resume across UTC midnight. The checkpoint binds the public-key target, branch seed and distinguished-point setting. Cumulative operation counts and compute time survive resume; active walks restart. Abrupt interruption can lose up to five minutes of newly collected points.

Use `--checkpoint PATH` for a custom checkpoint. Do not run multiple solvers against the same checkpoint file. Budget expiration saves the checkpoint and exits with a nonzero status. Small-curve runs do not implement checkpointing or a time limit. There is no hard memory limit. The computer must remain awake for work to progress.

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
./target/release/ecdlp-participant.exe bench --curve ecdlp-52 --threads 16 --trials 5
./target/release/ecdlp-participant.exe bench80 --seconds 30 --threads 22
python scripts/audit_ecdsa.py proofs/PROOF_FILE.json
```

The small-curve benchmark uses seeded synthetic targets and checks every recovered scalar against the known answer. The 80-bit benchmark measures the actual walk kernel for a bounded duration; it is not a completed discrete-log solve. Multithread scheduling makes trajectories nondeterministic even with a fixed target and branch seed. `--dp-bits` accepts 1–30; change defaults only after measuring.

Tests cover a published live proof, tampered signatures/messages/keys/handles/beacons, invalid dates and rounds, file overwrite protection, bounded inputs, and the required handle. The 80-bit field and scalar arithmetic are checked against `num-bigint`, point multiplication against upstream's BigUint implementation, and batched walk coefficients against the curve equation. Additional checks cover exceptional additions, both collision signs, and checkpoint round trips. The full participant suite currently contains 11 tests.

The Python audit independently checks low-s P1363 ECDSA and curve/subgroup membership using Python integer arithmetic. It does **not** verify BLS or rederive the public key with hash-to-curve; use it alongside the Rust verifier.

Measurements on an Intel Core Ultra 7 155H (16 cores, 22 logical processors):

| Workload | Threads | Measured result |
| --- | ---: | ---: |
| ECDLP-52 benchmark, median of 3 trials | 1 | 32.6 million ops/s |
| ECDLP-52 benchmark, median of 3 trials | 16 | 266.6 million ops/s |
| ECDLP-52 benchmark, median of 5 trials | 22 | 274.6 million ops/s |
| ECDLP-64 daily challenge | 16 | 19.619 seconds |
| ECDLP-80 kernel, 30-second benchmark | 22 | 140.7 million ops/s |

These are short measurements, not thermal steady-state guarantees. At the measured 80-bit throughput, the random-walk expected-work estimate `sqrt(pi*n/2)` gives about 2.7 hours. This estimate does not guarantee completion; sustained performance and collision timing vary. Five small-curve proofs passed the live site's stateless verifier and were accepted on its leaderboard. See [initial validation](docs/validation.json) and [80-bit validation](docs/validation-80.json).

## Upstream and provenance

This is a separate participation tool built on [grittygrease/ecdlp.live](https://github.com/grittygrease/ecdlp.live), pinned to commit [`a42866b2e0b27e3138e21fca99600efe1fdbb139`](https://github.com/grittygrease/ecdlp.live/tree/a42866b2e0b27e3138e21fca99600efe1fdbb139). Cargo.lock pins transitive dependencies.

- Upstream `ecdlp-core` supplies small-curve solving, challenge derivation, deterministic signing, and signature verification.
- `src/protocol.rs` adapts beacon verification from that revision's native solver CLI.
- `src/wide.rs` implements the local 80-bit arithmetic and walk backend.

Release builds use optimization level 3, thin LTO, and one codegen unit. The upstream repository had no LICENSE file at the inspected revision; this repository does not assert a license grant for upstream code.

Local proofs, logs, checkpoints, binaries, raw benchmark output, and the downloaded upstream checkout are excluded from Git.
