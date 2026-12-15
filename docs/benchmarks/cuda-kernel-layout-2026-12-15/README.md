# RTX 4090 CUDA kernel-layout experiment, December 15

These are complete solves of the same original, signed December 15 ECDLP-64 target (round 34829812, handle `jgajek`), rather than fixed-iteration throughput tests. Each fresh process used 131,072 GPU threads, 16 distinguished-point bits, one RTX 4090, and the same binary within its pair. BN-96 searched concurrently on the GPU. Native verification, comparison with the previously accepted ECDLP-64 target and signature, and the independent `scripts/audit_ecdsa.py` audit passed for all four saved proofs. These repeated proofs were not submitted.

| Pair | Kernel | Complete process wall | Proof compute time | Walk operations | Operations / proof compute second |
| --- | --- | ---: | ---: | ---: | ---: |
| [warp layout](warp/results.json) | L2 default | 17.131 s | 16.817 s | 19,762,511,872 | 1.175 billion |
| [warp layout](warp/results.json) | one walk per warp lane | 22.183 s | 21.319 s | 14,695,792,640 | 0.689 billion |
| [shared scratch](shared/results.json) | L2 default | 22.165 s | 21.746 s | 32,714,522,624 | 1.504 billion |
| [shared scratch](shared/results.json) | on-chip per-thread prefix scratch | 16.119 s | 15.526 s | 11,575,230,464 | 0.746 billion |

The warp candidate binary was SHA-256 `a38a1f8c8fe2a2488db3eff4f30ac959547c8bfc2569e0f88d4458eb399da9bb`; the shared candidate was `0a660f867d9610377cd48ae5bc6f4d9d72a1bfd547f9e835121c1e3a02819584`. Both were experimental development builds, not releases. The shared candidate passed RTX 4090 arithmetic and state-transition diagnostics on all nine CUDA-supported curves. The warp candidate passed the same checks. Source prototypes remain local and are not part of the released executable.

Collision searches stop after a random number of operations. The shared run's shorter wall time reflects its earlier collision, not faster processing: both experimental layouts processed fewer operations per second than their corresponding L2 baseline. The paired samples and concurrent BN-96 workload are too small to estimate general solve-time distributions. They do give negative evidence against replacing the default L2 kernel with either layout. Proofs are saved alongside the results for independent checking.
