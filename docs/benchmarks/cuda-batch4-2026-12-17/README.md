# RTX 4090 CUDA batch-four signed solve comparison

The experimental four-way affine batch kernel and published v0.7.45 L2 CUDA kernel each solved the same original signed December 14 and 15 ECDLP-64 and SS-68 targets on the Windows 11 RTX 4090 workstation. Every run started a fresh process with 131,072 GPU threads, 19 distinguished-point bits and the same BN-96 CUDA search (PID 28808) active in the background. The [guarded script](run.ps1) alternated run order across targets. The task finished all eight cases without timeout or failure.

| Original signed target | Baseline wall | Batch-four wall | Baseline million ops/s | Batch-four million ops/s | Batch-four rate change |
| --- | ---: | ---: | ---: | ---: | ---: |
| December 14 ECDLP-64 | 14.248 s | 16.600 s | 2,665.89 | 1,697.48 | −36.3% |
| December 15 ECDLP-64 | 21.338 s | 7.983 s | 2,666.82 | 1,676.80 | −37.1% |
| December 14 SS-68 | 4.367 s | 4.223 s | 2,369.71 | 1,514.19 | −36.1% |
| December 15 SS-68 | 5.885 s | 8.705 s | 2,425.86 | 1,578.69 | −34.9% |

The median paired operation-rate change was **−36.2%**. All four candidate rates were lower. Wall times varied in both directions because each Pollard-rho run followed a different random collision path; they do not override the consistent operation-rate result. BN-96 contention makes these measurements representative of the workstation's concurrent daily workload, not an uncontended peak or a result for larger curves. These solves do not support replacing the published L2 default with batch-four.

The [raw result rows](results.jsonl), [task log](task.log), eight proof JSON files, stdout/stderr and both executables' verification logs are archived here. The [manifest](manifest.json) pins every proof, the exact guarded script and both executable SHA-256 hashes. Each proof matches its earlier site-accepted signed target and deterministic signature. The [CI auditor](../../../scripts/audit_cuda_batch4_signed_2026_12_17.py) checks the original beacon, curve, signature, proof metadata, task completion, timings, independent ECDSA/curve verification and current native verification. These historical targets were not resubmitted.
