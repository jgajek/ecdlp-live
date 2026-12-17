# ECDLP-64 matched CUDA orbit-prefix experiment

The RTX 4090 ran three complete solves of the original signed December 17 ECDLP-64 target with the same fixed walk nonce, GPU geometry and 16-bit distinguished-point spacing. The baseline was the ECDLP-64 negation development binary (`2bf54441c76ec96553865315bae3444524e49d85cd89a8f51d454acd3d512580`, source commit `09fd799`); the candidate skipped two unused final prefix stores in the negation/cubic CUDA kernels (`fdd397358f30f38d7ece7b2882cb9022332f725250d6bd91daacea9760cc215c`, source commit `b503bb8`). Both passed RTX 4090 `cuda-check`. The ongoing ECDLP-96 production search shared the GPU throughout; the midnight sprint had not begun.

| Run | CUDA compute | Full process wall | Proof operations |
| --- | ---: | ---: | ---: |
| [Baseline first](../../validation/cuda-negation64-2026-12-17/proof.json) | 14,995 ms | 15.122 s | 20,467,154,944 |
| [Candidate](candidate-proof.json) | 15,018 ms | 15.139 s | 20,467,154,944 |
| [Baseline repeat](baseline-repeat-proof.json) | 14,975 ms | 15.105 s | 20,467,154,944 |

All proofs passed the native verifier and an independent ECDSA/curve audit. They have the same signed beacon, public key and deterministic signature, matching previously accepted site proof #3484; none was resubmitted. The raw UTF-16LE [candidate](candidate.stderr.log) and [repeat baseline](baseline-repeat.stderr.log) logs record the common nonce `2026121701`. The candidate's 23–43 ms compute difference from the two baselines is too small and in the wrong direction to establish an improvement. These are same-target observations under a concurrent GPU workload, so they do not rank the methods for all targets or an idle GPU. The prefix-store change remains experimental.

Exact hashes and measurements are recorded in [results.json](results.json).
