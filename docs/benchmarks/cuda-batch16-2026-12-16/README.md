# RTX 4090 CUDA batch-16 signed solve comparison

The experimental 16-way affine batch kernel was compared with the published v0.7.45 L2 CUDA kernel on the Windows 11 RTX 4090 workstation. Each process solved an original signed December 14 or 15 ECDLP-64 or SS-68 target from a fresh start, using the same device, 131,072 GPU threads and 19 distinguished-point bits. The first set alternated which binary ran first across targets; the second repeated the same eight cases after the GPU was warm. The two [raw result sets](first/results.jsonl) and [warm repeat](warm-repeat/results.jsonl), guarded [scripts](run-first.ps1), executable hashes and all sixteen proofs are archived. Every proof matches its earlier site-accepted target and deterministic signature, passes the released native verifier and an independent ECDSA/curve audit, and was saved without duplicate submission. The [CI audit](../../../scripts/audit_cuda_batch16_signed_2026_12_16.py) checks all sixteen cases.

| Signed target | Set | L2 baseline wall | Batch-16 wall | L2 baseline million ops/s | Batch-16 million ops/s |
| --- | --- | ---: | ---: | ---: | ---: |
| Dec 14 ECDLP-64 | First | 11.776 s | 7.024 s | 2,544.62 | 6,190.20 |
| Dec 14 ECDLP-64 | Warm repeat | 4.975 s | 13.163 s | 7,666.61 | 1,743.46 |
| Dec 15 ECDLP-64 | First | 7.414 s | 5.790 s | 7,727.96 | 6,148.63 |
| Dec 15 ECDLP-64 | Warm repeat | 6.437 s | 6.105 s | 7,770.39 | 6,080.10 |
| Dec 14 SS-68 | First | 1.825 s | 3.337 s | 6,031.43 | 5,577.93 |
| Dec 14 SS-68 | Warm repeat | 2.165 s | 2.125 s | 6,342.40 | 5,371.63 |
| Dec 15 SS-68 | First | 2.325 s | 2.226 s | 6,360.21 | 5,216.85 |
| Dec 15 SS-68 | Warm repeat | 2.187 s | 4.465 s | 6,404.48 | 5,831.75 |

The candidate had lower proof-normalized operation throughput in **seven of eight** matched pairs, including all four warm-repeat pairs. The first baseline ECDLP-64 run had an unusually low rate, consistent with a cold-start effect; its warm repeat reversed that pair's result. Full solve times also vary with the random collision path and startup cost. These sixteen completed solves support keeping the published L2 kernel as the default for these curves. They do not measure ECDLP-80/96 or BN-96, and do not establish a universal batch-size ranking. The batch-16 branch remains experimental.
