# RTX 4090 warp-cooperative CUDA signed-solve screen

An isolated warp-cooperative CUDA prototype (source commit `0f46251`) shares one field inversion across 32 GPU lanes. It passed the RTX 4090 `cuda-check` hardware self-test with 69 registers and no local-memory spill. To screen its actual solve speed, the prototype and the exact published [v0.7.13 CUDA executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.13) each solved the original signed December 14 and 15 ECDLP-64 targets from fresh processes. The [guarded script](run.ps1) reversed binary order on the second target and used the same 131,072 GPU threads, 19 distinguished-point bits and active BN-96 background process (PID 28808) in every case.

| Original signed target | Published baseline wall | Warp wall | Baseline million ops/s | Warp million ops/s | Warp rate change |
| --- | ---: | ---: | ---: | ---: | ---: |
| December 14 ECDLP-64 | 14.440 s | 28.840 s | 2,661.63 | 1,445.56 | −45.7% |
| December 15 ECDLP-64 | 23.042 s | 21.181 s | 2,684.48 | 1,432.77 | −46.6% |

The warp kernel's proof-normalized operation rate was lower in both pairs. Wall time varied with random collision lengths, so the second target's shorter warp wall time does not imply faster search. This is a screen under the workstation's concurrent daily GPU load, not an uncontended peak or evidence for ECDLP-80/96 or BN-96. The prototype is not being ported into the current default CUDA solver on this evidence.

The [four raw result rows](results.jsonl), four complete proof JSON files, stdout/stderr, both executables' verification logs, hardware-check logs, [candidate source patch](candidate.patch) and [manifest](manifest.json) are archived here. The source patch applies to public base commit `142bfa2`; it contains both the GPU initialization and warp-kernel prototype edits used in the tested executable. The manifest pins the patch, exact prototype, published executable, guarded script and proof SHA-256 hashes. Each proof matches the earlier site-accepted signed target and deterministic signature. The [CI auditor](../../../scripts/audit_cuda_warp_signed_2026_12_17.py) checks those matches, the RTX 4090 self-test, native verification with the current executable, independent curve/ECDSA verification and process/proof timing consistency. These historical targets were not resubmitted.
