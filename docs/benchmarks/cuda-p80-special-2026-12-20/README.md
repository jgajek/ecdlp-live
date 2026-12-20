# ECDLP-80: modulus-specific CUDA reduction

An opt-in CUDA candidate replaces the three general `q * p` limb products in Montgomery reduction with shifts and subtractions for the ECDLP-80 modulus `p = 2^80 - 65`. It leaves the released kernel selection unchanged. The candidate lives on the isolated local branch `codex/cuda-p80-precomp` at commit `9f573bc`; the tested Windows CUDA executable has SHA-256 `494886ba5004f44b1c7febba7c59c2a3f9a4fc8b728c868eebd3dfc267471d99`.

All three runs on the Windows 11 i9-14900K/RTX 4090 workstation used **the same original signed December 20 UTC ECDLP-80 target**, that exact executable, 65,536 GPU threads, 12 distinguished-point bits, and the same verified 75%-filled public table with 805,306,368 endpoints in 2³⁰ slots. Only `ECDLP_CUDA_P80_SPECIAL=1` versus `0` changed kernel selection. The public table's original construction is excluded; each process verified and loaded its 16 GiB cache before the online solve.

| Kernel | Complete signed proof | Online solve | Cache load | Proof timer |
| --- | --- | ---: | ---: | ---: |
| Specialized | [proof](run-1-special-proof.json) | 92.744 s | 41.872 s | 92.734 s |
| Generic | [proof](run-1-baseline-proof.json) | 93.017 s | 39.894 s | 93.010 s |
| Generic repeat | [proof](repeat-1-baseline-proof.json) | 92.816 s | 41.760 s | 92.804 s |

The specialized run was 0.30% faster than the first generic run and 0.08% faster than the generic repeat. The two generic runs themselves differed by 0.201 s. This is insufficient evidence of a dependable speed gain; keep the released generic default pending more signed same-target comparisons. The second specialized repeat was skipped to preserve the midnight CUDA sprint window.

The [specialized](run-1-special.stdout.log), [generic](run-1-baseline.stdout.log), and [generic repeat](repeat-1-baseline.stdout.log) outputs report separate cache and online times. All three proofs passed the native verifier after archive copy and have the same signed beacon, public key, message and signature as the accepted [December 20 proof](../daily-2026-12-20/ecdlp-80/ecdlp-80-34973812-jgajek.json); no duplicate submission was made. The specialization also passed 8,192 independent big-integer arithmetic vectors and an exact 8,192-step precomputed-walk comparison with the generic kernel. The cache identity reconstruction was checked byte-for-byte against the original kernel source, allowing the unchanged public table to be reused.
