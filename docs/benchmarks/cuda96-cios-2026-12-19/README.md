# Integrated CUDA Montgomery multiplication: two matched signed solves

The RTX 4090 workstation compared the published v0.7.53 CUDA L2 kernel with the draft integrated (CIOS) 96-bit Montgomery multiplication on the **same original signed December 18 ECDLP-64 target**. Two fixed offline walk nonces gave equal group-operation counts within each pair. Four fresh processes ran in baseline–candidate–candidate–baseline order on December 19 while the persistent BN-96 CUDA search shared the GPU. They saved proofs locally and made no duplicate submissions.

| Walk nonce | Baseline complete CUDA compute | CIOS complete CUDA compute | Equal operations | CIOS proof-normalized rate |
| --- | ---: | ---: | ---: | ---: |
| `2026121801` | 20.931 s | 23.854 s | 23,110,352,896 | 12.254% lower |
| `2026121802` | 16.649 s | 17.097 s | 15,636,103,168 | 2.620% lower |

The corresponding fresh-process wall times were 21.509/23.903 s in the first pair and 16.695/17.175 s in the second. Each report row records the BN-96 GPU process as a peer. The draft was slower in both matched solves, so this evidence does not support replacing the released L2 multiplication for ECDLP-64. The workloads shared a GPU, and two pairs do not establish a performance distribution or the result for ECDLP-96 and BN-96. Those larger curves have no matched complete-solve comparison for this draft.

The [runner result](results.json) pins both executable SHA-256 hashes and the [signed beacon](beacon.json) hash. Its PowerShell UTF-8 BOM was removed for the repository's plain-UTF-8 benchmark loader; the JSON values are unchanged. The exact [runner](runner.ps1) and [UTC guard](watcher.ps1) are archived. The report's `ops` fields are null because the collector read a nonexistent proof key; the proof files' `total_ops` fields are the measured operation counts above. The four raw proofs, UTF-16 PowerShell process logs and native verifier outputs are archived in the named case directories. Run `python scripts/audit_cuda96_cios_2026_12_19.py --binary PATH_TO_ECDLP` from the repository root. It checks every proof hash and process identity, the matched target and operation counts, the curve ECDSA signature independently, and the signed beacon and derived key with the native verifier.
