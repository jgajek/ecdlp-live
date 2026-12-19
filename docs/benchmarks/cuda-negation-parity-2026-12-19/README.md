# RTX 4090 CUDA negation parity: complete signed solves

The CUDA negation-orbit walk treats a curve point and its opposite as one
search location. The released v0.7.60 kernel chooses the representative by
computing the negative y-coordinate and comparing the two 96-bit residues.
For an odd prime field and nonzero y, exactly one of those two
**Montgomery-encoded** residues is even. The candidate chooses the even one by testing a single bit
and only computes the negative coordinate when needed. The CPU reference uses
the same rule. The candidate changes the walk and uses checkpoint schema v2;
v1 checkpoints are deliberately rejected instead of silently resumed.

We used the same original signed ECDLP-64 targets and two fixed walk nonces per
date. Every entry below is a fresh, complete solve on the Windows 11 RTX 4090
workstation, with 32,768 GPU threads and 20 distinguished-point bits. Runs
alternated control–candidate–candidate–control while the separate ECDLP-96
CUDA job (PID 14268) shared the GPU. Every proof passed the published native
verifier and an independent ECDSA/curve audit. These retrospective proofs were
not resubmitted.

First, the released full-point and released negation kernels were screened on
the December 18 target. The negation kernel's group-operation rate was only
71.775% and 72.825% of full-point L2 in the two pairs. A two-point quotient
reduces the expected collision work by roughly √2, so these rates put the
released mode near the theoretical break-even point. Actual solve durations
differ because the walks encounter different collisions.

| December 18 nonce | Full-point solve, operations | Released negation solve, operations | Negation / full-point operation rate |
| --- | ---: | ---: | ---: |
| `2026121801` | 21.311 s, 23.110 billion | 46.030 s, 35.827 billion | 71.775% |
| `2026121802` | 17.126 s, 15.636 billion | 27.743 s, 18.446 billion | 72.825% |

The parity candidate was then compared with the released negation mode across
two signed targets. The periodic on-device rate in each **complete** solve
rose by 0.894–0.979% where both sides logged a sample. The candidate's kernel
used 64 registers per thread, down from 70, with no local-memory spill. The
proof-normalized rates and complete times vary more, especially for short
walks, because initialization and collision lengths differ. The December 19
first control finished before the first periodic rate sample.

| Signed target, nonce | Released negation complete solve | Parity complete solve | First logged GPU operation rate, released → parity |
| --- | ---: | ---: | ---: |
| Dec 18, `2026121801` | 46.044 s, 35.827 billion ops | 42.575 s, 32.824 billion ops | 952.62 → 961.82 M/s (+0.966%) |
| Dec 18, `2026121802` | 27.830 s, 18.446 billion ops | 46.463 s, 36.541 billion ops | 952.00 → 960.51 M/s (+0.894%) |
| Dec 19, `2026121901` | 13.954 s, 5.318 billion ops | 40.969 s, 31.222 billion ops | no control sample → 959.08 M/s |
| Dec 19, `2026121902` | 24.464 s, 15.301 billion ops | 31.994 s, 22.649 billion ops | 952.87 → 962.20 M/s (+0.979%) |

The [released-mode screen](v1-screen/results.json), [December 18 parity
comparison](v2-compare/results.json), and [December 19 parity
comparison](v2-dec19/results.json) preserve the exact run order, binary
hashes, proof hashes, peer PID, wall times, operations, raw logs and proofs.
The original signed [December 18](beacon.json) and [December
19](beacon-dec19.json) beacons are archived. The exact [screen
runner](run-v1-screen.ps1), [December 18 comparison
runner](run-v2-compare.ps1), [December 19 comparison
runner](run-v2-dec19.ps1) and [CI auditor](../../../scripts/audit_cuda_negation_parity_2026_12_19.py)
make the evidence reproducible and independently check the signatures and
same-target pairing. The published v0.7.60 CUDA executable SHA-256 is
`4bc0b8148a8a771691293df3e016c5839e648a067d4e4f50b46f7b1c48ea7649`;
the candidate SHA-256 is
`07781b11e221863a64b4a6dbf3d8f5b08030b518c9470717d8fc7c0a5158de35`.

The parity change is a small consistent kernel-rate improvement in this
ECDLP-64 sample. It is still opt-in. These complete 32-bit-effective solves do
not establish a speedup on ECDLP-80 or ECDLP-96, and the active ECDLP-96 job
was not restarted or switched. A future 48-bit comparison needs complete
signed 96-bit solves under both kernels.
