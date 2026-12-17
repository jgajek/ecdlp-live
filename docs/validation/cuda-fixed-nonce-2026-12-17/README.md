# Fixed-nonce CUDA signed-solve validation

The development CUDA executable with SHA-256 `b63fcf007387d073b496fb0cee208c2861b297985bcf802e0e749611fa9e2dde` completed the original signed December 17 ECDLP-36 target twice on the RTX 4090. Both runs used `--backend cuda --gpu-threads 131072 --dp-bits 5 --max-points 500000 --max-seconds 120 --cuda-walk-nonce 20261217`, the same archived beacon, separate `--out` files and no checkpoint. ECDLP-96 was running on the same GPU. These were offline validations; the site had already accepted the identical handle-bound signature as [proof #3490](https://ecdlp.live/proof/3490).

| Complete signed solve | GPU walk operations | Proof compute clock |
| --- | ---: | ---: |
| First process, cold CUDA setup | 2,097,152 | 7.726 s |
| Second process, warm CUDA device | 2,097,152 | 0.243 s |

The equal walk counts demonstrate that this nonce can hold the collision path fixed for a same-binary, same-target comparison. The large setup difference means these clocks do not rank kernels. A future comparison must run both binaries on complete signed targets with the same nonce and record setup and search separately. Resuming an old checkpoint does not do this: checkpoints retain distinguished points, while each ordinary resume starts new walks from a fresh time-based nonce.

Both [proofs and nonce-bearing logs](results.json) match the accepted beacon, key, message and signature. `python scripts/audit_cuda_fixed_nonce_2026_12_17.py --binary target/release/ecdlp.exe` pins their hashes, verifies both proofs with the native client and repeats the independent curve/ECDSA audit. The candidate executable itself is identified by its hash; a CPU-only CI executable can verify these proofs.
