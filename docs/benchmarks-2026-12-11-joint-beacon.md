# Complete signed solves with joint beacon verification

The post-v0.7.10 development build verifies the same quicknet signature equation with one joint Miller loop and one final exponentiation. It prepares and caches the two fixed G2 points once per process. Signature decoding, subgroup validation, randomness hashing and the pinned public key stay checked. The live record sprint prepares these fixed parameters before waiting for midnight.

The comparison uses the Windows 11 x64 workstation with an i9-14900K and RTX 4090. Each timing covers a fresh CPU process from launch through writing a complete original signed daily proof. Both binaries use `auto`, four CPU workers and the same December 9–11 targets. Binary order alternates by repetition. The pre-existing ECDLP-96 CUDA job stays active throughout; these are paired development measurements under that concurrent load. No comparison proof was submitted.

| Curve | Initial sample: v0.7.10 | Initial sample: development | Larger sample: v0.7.10 | Larger sample: development |
| --- | ---: | ---: | ---: | ---: |
| `ecdlp-36` | 30.580 ms | 30.498 ms | 31.376 ms | 29.279 ms |
| `ss-36` | 30.645 ms | 27.959 ms | 30.595 ms | 28.413 ms |

Cells are median complete wall times. The initial sample has 15 proofs per curve and binary: five repetitions of each of three signed targets, 60 solves total. Its ECDLP-36 difference was inconclusive, so a second sample used 20 repetitions per target: 60 proofs per curve and binary, 240 solves total. Both samples are retained. In the larger sample, the observed medians decreased by 2.096 ms (6.7%) and 2.183 ms (7.1%). Process timing and parallel rho completion vary; these observations do not guarantee a future submission time or establish a GPU search speedup.

Every one of the 300 proofs passed native verification, independent Python curve/subgroup/ECDSA auditing, and the published v0.7.10 verifier's original beacon equation and target checks. The new joint equation also has regression comparisons against separate pairings, valid-subgroup forgeries, identity and malformed encodings, a non-subgroup point, wrong rounds and concurrent initialization.

The [initial sample](benchmarks/beacon-2026-12-11/series-5/results.json) and [larger sample](benchmarks/beacon-2026-12-11/series-20/results.json) retain every timing, proof path and SHA-256, including outliers. Their adjacent `collect.ps1` files are the exact workstation runners; they call the repository's `scripts/benchmark-workstation-cpu.ps1`. The source hashes and baseline commit identify the development change independently of its eventual merge commit. Both original workstation source-byte hashes and LF-normalized hashes are retained so Windows and Linux checkouts can be compared.

- Published v0.7.10 CUDA executable SHA-256: `1895f63b61f4d3bff741be74ee0e94608fc2ddd37b6ab0de09f38651a772d1a9`.
- Development CUDA-enabled executable SHA-256: `b793485fa3395f02a9693980ffbea522c75009b77b2b49555172e67c3c83316d`.

The [workstation comparison matrix](benchmarks.md) retains its common published-binary baseline across all curves and methods. This page records the focused development experiment for the two immediate record candidates.
