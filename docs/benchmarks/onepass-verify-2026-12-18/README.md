# One-pass proof verification on original signed targets

The RTX 4090 workstation compared a mainline CUDA executable (SHA-256 `84461fb5efa9ed80355bc0115287d88d9e07fc71338a4e994f303e584c9586b7`, source `06cf796`) with a candidate (SHA-256 `0d286b4225c3f624bb82557eb632a44b8f3da859fbaf786f3f5869fbccda6c83`). The only source change in the proof path reuses the public key and canonical message already returned by the signature verifier, instead of deriving them a second time. The same BLS beacon check, ECDSA signature check and comparisons against the saved proof remain in place.

Each executable completed fresh, offline solves of the **original signed December 17 and 18** targets. Four CUDA BSGS curves (ECDLP-36/52 and SS-36/52) used 65,536 GPU threads and 26-bit baby tables; two CPU curves (ECDLP-36 and SS-36) used four CPU threads. For each day and mode, a baseline run preceded the candidate and another baseline followed it. Every run saved its own proof and outcome. All 36 proofs pass the released native verifier and independent ECDSA/curve audit; repeated proofs for a target have the same public key and deterministic signature. No proof was resubmitted to the site.

| Mode and curve | Baseline median proof-ready time | Candidate median proof-ready time |
| --- | ---: | ---: |
| CUDA BSGS ECDLP-36 | 27.3 ms | 46.9 ms |
| CUDA BSGS SS-36 | 9.0 ms | 22.4 ms |
| CUDA BSGS ECDLP-52 | 48.1 ms | 49.9 ms |
| CUDA BSGS SS-52 | 39.7 ms | 50.1 ms |
| CPU ECDLP-36 | 15.4 ms | 15.3 ms |
| CPU SS-36 | 18.1 ms | 17.6 ms |

The [exact per-run report](audited-results.json) records raw proof and outcome hashes, times and binary hashes. The [compact evidence archive](evidence.zip) preserves all 36 proofs, their outcomes and 24 raw logs; the [audit script](../../../scripts/audit_onepass_verify_2026_12_18.py) opens it and checks every complete signed solve. CUDA BSGS preparation took place before reading each beacon file and is excluded from the displayed proof-ready times. The production BN-96 GPU search and CPU ECDLP-80 comparison shared the workstation. GPU solve times varied by tens of milliseconds between repeats, much more than the verifier's few milliseconds of work. These observations do **not** establish an end-to-end speedup. The change removes a deterministic duplicate computation, but the competitive midnight bottleneck remains signed-beacon arrival.
