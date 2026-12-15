# RTX 4090 CUDA prefix-layout signed solves, December 15

All six rows are **complete solves** of the same original signed December 15 ECDLP-80 target, round 34829812, handle `jgajek`. Every fresh process used 131,072 GPU threads, 20 distinguished-point bits and the same RTX 4090. A checkpointed BN-96 daily search also ran on the GPU during the comparison. A previously accepted ECDLP-80 proof fixed the expected public key and signature. Each new proof passed the native verifier and an independent curve/ECDSA audit; repeated same-target proofs were not submitted.

| Sequential pair | Kernel | Complete process wall | Proof work | Work / proof compute time |
| --- | --- | ---: | ---: | ---: |
| [Conditional write](branch/results.json) | Released L2 | 625.228 s | 1.503 trillion ops | 2.407 billion ops/s |
| [Conditional write](branch/results.json) | Skip final prefix write with a loop condition | 508.514 s | 1.217 trillion ops | 2.394 billion ops/s |
| [Split loop](split/results.json) | Released L2 | 693.514 s | 1.668 trillion ops | 2.410 billion ops/s |
| [Split loop](split/results.json) | Compute final product outside the prefix loop | 800.479 s | 1.944 trillion ops | 2.430 billion ops/s |
| [Reverse order](reverse/results.json) | Split loop | 746.792 s | 1.832 trillion ops | 2.456 billion ops/s |
| [Reverse order](reverse/results.json) | Released L2 | 993.666 s | 2.404 trillion ops | 2.420 billion ops/s |

The released baseline is the checksum-verified [v0.7.39 Windows CUDA executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.39), SHA-256 `ca6e2a3029f95f8005179ba826cb811a08a4288b55dc71ea798987932bd574b6`. The conditional candidate is `11e3908134767c894839e0ccd3b012b2e99365054e08fcbe8d3640095fb2ee26`; the loop-split candidate is `814f331ffed11f6933f1e58c8fbc4be0357cfc020769df6dec0de4b91d32778d`. Both candidates were development builds from v0.7.39. The loop-split candidate passed RTX 4090 hardware arithmetic and walk checks on all nine CUDA curves, retained 64 registers per thread with no reported local-memory spill, and passed 367 local release-mode tests. The conditional candidate passed the same hardware checks but was slower in its long signed pair and is not included in the source change.

The proof-bound rate divides each proof's group-operation count by its compute timer, so it includes setup, host handling and checkpoint work. The split loop was 0.8% faster by that measure in baseline-first order and 1.5% faster in candidate-first order. The live progress logs reported about 2.466 versus 2.443 billion ops/s, then 2.487 versus 2.442 billion ops/s. Those progress rates are diagnostic context; the archived table uses only completed signed solves. Random collision length explains why the faster kernel did not always have the shorter wall time. Two pairs on one target and a shared GPU establish a small observed throughput gain, not a population-wide solve-time guarantee.
