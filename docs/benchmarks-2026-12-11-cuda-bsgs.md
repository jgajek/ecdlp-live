# Development CUDA BSGS: original daily solves on the RTX 4090

The experimental native CUDA baby-step/giant-step solver completed four original December 11, 2026 daily challenges. All saved proofs passed the native beacon/target/signature verifier, the published v0.7.10 verifier, and an independent Python curve/subgroup/ECDSA audit. Nothing was submitted. These are development results; the executable reports 0.7.11 but is not the published release build.

The reference workstation is Windows 11 x64, Intel Core i9-14900K and one RTX 4090 with 24 GiB VRAM. Each case launches a fresh process with a signed daily beacon file, 32,768 GPU threads and 128 threads per CUDA block. The complete wall timer includes process startup, beacon verification, target derivation, GPU setup, table construction, search, proof signing/verification, durable output and process cleanup. The original v0.7.9 CUDA rho comparison used the same daily targets and GPU thread count, with its own recorded setup and random-walk behavior.

| Curve | Published v0.7.9 CUDA rho | Development CUDA BSGS | Original signed proof |
| --- | ---: | ---: | --- |
| `ecdlp-36` | 7.283 s | 0.709 s | [proof](benchmarks/bsgs-2026-12-11/cold/ecdlp-36/proof.json) |
| `ss-36` | 7.095 s | 0.256 s | [proof](benchmarks/bsgs-2026-12-11/cold/ss-36/proof.json) |
| `ecdlp-52` | 19.235 s | 0.451 s | [proof](benchmarks/bsgs-2026-12-11/cold/ecdlp-52/proof.json) |
| `ss-52` | 9.585 s | 0.444 s | [proof](benchmarks/bsgs-2026-12-11/cold/ss-52/proof.json) |

Both columns are single full solves per curve. Driver/compiler caches, clocks, thermals and background activity were uncontrolled; the first new process had noticeably higher startup cost. The methods and client versions differ, and rho completion varies with the target and walk. This sample shows the new candidate completed these four cases faster; it does not establish a general CPU/GPU ranking or a future solve-time guarantee. The [common comparison](benchmarks.md) retains the published baseline across CPU methods and all 40 curves.

The new solver constructs a reusable table from the public generator, keeping both point signs in one lookup. Its 36-bit tables use 2^17 babies; the 52-bit tables use 2^27. Full-width coordinate keys avoid truncated-fingerprint matches. At half load, each 52-bit table uses 3 GiB for keys and indices, plus bounded work buffers. Complete scalar recovery is checked in the original curve before signing. Tables currently live only in process memory and are rebuilt on a new launch.

The [raw record](benchmarks/bsgs-2026-12-11/cold/results.json) identifies the exact executable hash, source commit and LF-normalized source hashes, configuration, complete wall times and proof hashes. Search-only phase diagnostics are retained separately and are not complete solve benchmarks. A directly timed full beacon-to-proof path after preparation, reuse across signed targets, live record integration and GPU thread tuning remain to be validated. The existing midnight attempt remains on the validated CPU client until that work is ready.

The initial GPU run failed before producing any proof because the default launch block exceeded the builder's resource limit. The measured candidate uses explicit 128-thread blocks. CPU tests execute the exact production seed, table and lookup code, including both signs, identities, wrapped scalars and continuation across bounded launches; launch-index emulation is thread-local. The full development debug suite passed 313 tests, with two hardware-only tests ignored on the build host. NVIDIA NVRTC 12.9 accepts the new kernels for `sm_89`; those compiler checks are not performance measurements.
