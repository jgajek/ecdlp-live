# First complete RTX 4090 BN-96 cubic-orbit solve

The published v0.7.45 Windows CUDA client solved the original signed December 17, 2026 BN-96 target on one RTX 4090, using 131,072 GPU threads and the six-point cubic/negation quotient walk. The persistent daily runner submitted the verified proof directly from the workstation. The site accepted [proof #3511](https://ecdlp.live/proof/3511), reporting daily rank 2 at receipt and no all-time record. This is one stochastic solve, not a representative time distribution or a matched comparison with full-point rho.

| Measure | Result |
| --- | ---: |
| Original signed round | 34887412 |
| Native CUDA compute | 45,570.486 s (12.658 h) |
| Walk operations | 139,612,711,288,832 |
| Average proof-normalized rate | 3.064 billion operations/s |
| Site midnight-to-arrival clock | 45,629.541 s |
| Site proof | [#3511](https://ecdlp.live/proof/3511) |

The [proof](proof.json) and [exact site receipt](site-receipt.json) match on curve, round, handle, compressed public key, signature and compute time. The proof SHA-256 is `0aadda91677914d678653de23316760e91920a836a38ca619e3066e9f4b81d80`. The solver was the published v0.7.45 CUDA executable, SHA-256 `7d3c7ba9ce63e2f9fbcec314d76e54cf2f7e77319532da4bdbd8b10feb94f7fc`. Published v0.7.48 CPU and CUDA verifiers independently accepted the proof; their executable hashes were `06d6a3dcc15884fdf0f7ac54bfe130e749164ea4a7317c6e6ac2dcc5a9864366` and `2c78ad924f67e2e59e711477ed5cf433c28c7144d2e2b4baf877cd5f92390379`. The separate Python integer-arithmetic ECDSA/curve audit passed. The [CI artifact check](../../../scripts/test_benchmark_cpu.py) rechecks the hashes, receipt binding, Python audit and native verifier.

The v0.7.45 solver's CUDA progress log ended at 45,562.8 seconds, 3.064 billion operations/s and 1,039,770 distinguished points. Its earlier checkpoints are search-progress data, not additional solves. The receipt's site clock includes the daily runner's earlier seven CUDA/CPU jobs and submission delay; it is separate from BN-96's compute timer. ECDLP-96 began immediately after this proof, using the remaining daily budget.
