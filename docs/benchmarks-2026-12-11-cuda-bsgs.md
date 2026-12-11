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

The [cold-process record](benchmarks/bsgs-2026-12-11/cold/results.json) identifies the exact executable hash, source commit and LF-normalized source hashes, configuration, complete wall times and proof hashes. Search-only phase diagnostics are retained separately and are not complete solve benchmarks.

## Complete proofs after preparation

A second candidate builds its table and prepares the fixed beacon-verification points **before reading each signed beacon**. It then times the contiguous interval through beacon verification, target derivation, search, signing, full proof verification and durable output. The same table handles three different original daily targets, December 9–11, within one process. All 36 proofs across three thread configurations passed both native verifiers and independent ECDSA audits. No network delivery or process startup is included in these online intervals.

| Curve | 32,768 GPU threads | 65,536 GPU threads | 131,072 GPU threads |
| --- | ---: | ---: | ---: |
| `ecdlp-36` | 3.702 ms | 6.552 ms | 4.326 ms |
| `ss-36` | 2.853 ms | 4.962 ms | 4.915 ms |
| `ecdlp-52` | 10.686 ms | 10.315 ms | 11.588 ms |
| `ss-52` | 10.339 ms | 10.656 ms | 11.468 ms |

Cells are three-target medians. The [prepared record](benchmarks/bsgs-2026-12-11/prepared/results.json) retains every proof, setup cost and exact source/binary identity. At 32,768 threads, setup took 0.210–0.387 seconds per curve in this sample. Retain 32,768 for record preparation: the larger configurations show no consistent complete-proof improvement, and the 65,536-thread ECDLP-52 difference is under 0.4 ms. These measurements use one curve per client and do not establish a prepared CPU/GPU ranking.

## Simultaneous midnight-path rehearsals

Two further series exercise the complete record runner across the same three signed daily beacons, with separate CPU-only, mixed CPU/CUDA and all-CUDA modes. All 60 original daily proofs passed the native verifier, published v0.7.10 verifier and independent ECDSA audit. Retrying an existing output directory failed without changing any saved proof or outcome. The [initial series](benchmarks/bsgs-2026-12-11/sprint-1/results.json) is preserved; the [final candidate series](benchmarks/bsgs-2026-12-11/sprint-2/results.json) includes the public-generator table checks used before midnight.

| Curve | CPU-only mode | Mixed mode | All-CUDA mode |
| --- | ---: | ---: | ---: |
| `ecdlp-36` | 18.174 ms | 18.735 ms | 6.138 ms |
| `ss-36` | 18.661 ms | 18.329 ms | 11.394 ms |
| `ecdlp-52` | — | 14.153 ms | 15.767 ms |
| `ss-52` | — | 17.544 ms | 14.766 ms |

These are medians of complete local signed-beacon-to-durable-proof intervals. CPU-only mode runs two curves; the other modes run all four concurrently. Mixed mode keeps the two 36-bit curves on CPU. GPU modes use 32,768 threads per curve. Final setup took 0.00064 seconds for CPU-only, 0.630 seconds for mixed and 0.719 seconds for all-CUDA. The small sample and shared-stream scheduling limit stronger rankings, but all-CUDA improved both 36-bit medians while completing the added 52-bit proofs. That candidate is armed for December 12 UTC with conditional submissions under the authorized handle. No benchmark proof was submitted and no site record has been claimed.

The initial GPU run failed before producing any proof because the default launch block exceeded the builder's resource limit. The measured candidate uses explicit 128-thread blocks. CPU tests execute the exact production seed, table and lookup code, including both signs, identities, wrapped scalars and continuation across bounded launches; launch-index emulation is thread-local. The full development debug suite passed 313 tests, with two hardware-only tests ignored on the build host. NVIDIA NVRTC 12.9 accepts the new kernels for `sm_89`; those compiler checks are not performance measurements.
