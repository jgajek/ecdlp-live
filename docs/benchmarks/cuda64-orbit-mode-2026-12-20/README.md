# ECDLP-64 CUDA full-point versus negation-orbit solve

The RTX 4090 completed two fresh solves of the same original signed December 17, 2026 ECDLP-64 target with the published v0.7.65 CUDA executable. One used the full-point L2 walk and one used the opt-in negation quotient. Both used 131,072 GPU threads, 16 distinguished-point bits and fixed nonce `2026121701`; BN-96 was searching on the same GPU throughout. The nonce fixes the starting walks *within* a mode, but changing orbit changes the walk, so the two searches need not take the same number of operations. The exact binary and beacon hashes are in [results.json](results.json), and [run.ps1](run.ps1) records the commands. No proof was resubmitted because this handle's December 17 target was already accepted.

| Mode | Complete process wall | Native compute | Proof operations | Operations per compute second |
| --- | ---: | ---: | ---: | ---: |
| [Full point](full/proof.json) | 35.693 s | 34.589 s | 19,661,848,576 | 568.442 million |
| [Negation quotient](negation/proof.json) | 35.687 s | 34.904 s | 12,816,744,448 | 367.200 million |

The quotient used 34.8% fewer operations on this target, but processed operations 35.4% slower; complete wall times were effectively equal. A single target under a concurrent GPU load does not establish expected time for either mode. It provides no measured reason to enable negation for ECDLP-96, which has different field and collision size. The current full-point 96-bit profile remains in place pending a proof-backed comparison on that curve.

Both saved proofs passed the v0.7.65 native verifier, including the pinned drand signature and beacon-derived target, and `python scripts/audit_ecdsa.py` independently checked their curve, subgroup, canonical handle-bound message and ECDSA signature. The archived logs and SHA-256 values preserve the exact observations. The first task launch failed before search because its Task Scheduler environment lacked NVRTC; the corrected `run.ps1` adds the same runtime directory used by the production supervisor. That failed launch is excluded from the table.
