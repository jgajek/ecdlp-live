# Cooperative CUDA inversion on an original signed ECDLP-64 target

The RTX 4090 workstation completed six offline solves of the original
December 24 UTC ECDLP-64 target (signed drand round `35089012`). The candidate
shares one field inversion across four CUDA lanes in each 128-thread block.
This changes the inversion schedule, not the curve walk, distinguished-point
rule, checkpoint layout, or recovered scalar. It is an opt-in experiment
inspired by [Gunnar Evermann's cooperative `pre96` inversion](https://github.com/gevermann/ecdlp-live-toolkit/blob/21c8ca520c95/solvers/pre96/pre96_field32.cuh),
with credit retained in the source. Our Montgomery arithmetic and L2 walk are
different from that implementation.

Both arms used 65,536 GPU threads, the L2 full-point kernel, one million
maximum distinguished points, a 120-second limit for nonce `2026122401`, and
a 180-second limit for nonce `2026122402`. The released v0.7.94 executable has
SHA-256 `27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343`.
The candidate v0.7.94 development executable has SHA-256
`dd289e5aa66b96d2f643c22f04afdf5b776752e8ab0f215ba8549a152fb28719`.
Only the candidate had `ECDLP_CUDA_BLOCK_INV=1`. The live BN-96 search and
ECDLP-96 public-table build shared the GPU during these runs.

| Fixed walk nonce and run order | Released compute | Candidate compute | Exact operations per arm | Compute reduction |
| --- | ---: | ---: | ---: | ---: |
| `2026122401`, released then candidate | [7.479 s](official-nonce2026122401-proof.json) | [6.380 s](block-nonce2026122401-proof.json) | 13,152,813,056 | 14.7% |
| `2026122401`, candidate then released | [7.481 s](official-nonce2026122401-replay2-proof.json) | [6.418 s](block-nonce2026122401-replay2-proof.json) | 13,152,813,056 | 14.2% |
| `2026122402`, released then candidate | [10.955 s](official-nonce2026122402-proof.json) | [9.486 s](block-nonce2026122402-proof.json) | 19,712,704,512 | 13.4% |

Across the three matched pairs, the candidate reduced summed CUDA compute
time from 25.915 to 22.284 seconds (14.0%). Identical nonce, operation count,
public key and signature in each pair show that the arithmetic change did not
shorten the random walk. All six complete proofs passed the released native
verifier and `scripts/audit_ecdsa.py`, which independently checks the original
curve, subgroup, beacon-derived message and ECDSA signature. These are repeat
solves of a previously submitted target; none was submitted again.

The candidate passed RTX 4090 [`cuda-check`](cuda-check-block.log) across all
nine CUDA curves, including independent CPU/L2 walk comparisons and exceptional
addition cases. It also passed [`cuda-check` with the P96 arithmetic
specialization](cuda-check-block-p96-special.log). No complete signed ECDLP-80,
ECDLP-96 or BN-96 comparison has been made with this variant, so this result
does not establish a speed gain at 40–48 bits of effective security. The
ordinary kernel remains the default until those full solves are measured.
