# Published v0.7.94 Char3 workstation rehearsal

The published [Windows CUDA archive](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.94)
has SHA-256 `845f7362056a706f441d70c8f22a112d2aca135ed8b6a4723d8680370880113c`.
Its `ecdlp.exe` has SHA-256
`27f28a86490f77905849c26f28f1f0e13ff2e38fbd0dbc06716625acdb545343`.
The archive checksum matches the published `SHA256SUMS`; the executable passed
`cuda-check` on the RTX 4090 with the workstation's pinned NVIDIA NVRTC 12.9.86
runtime. QPA itself runs on the CPU.

On the Windows 11 i9-14900K/RTX 4090 workstation, the release archive's
`workstation-char3-sprint.ps1` ran its no-submission rehearsal against the
archived signed December 24 beacon and the previously validated reusable public
factor bases. It completed Char3-163 first in **13.185 s** and Char3-97 second
in **2.890 s**, each at 16 CPU threads. The [Char3-163](char3-163-35089012-jgajek.json)
and [Char3-97](char3-97-35089012-jgajek.json) proofs match the original
[accepted site targets](../validation-char3-qpa-2026-12-24/README.md), including
their beacon, derived public key and signature. Both pass the exact published
binary's verifier and the pinned-proof audit in
`scripts/audit_char3_sprint_2026_12_24.py`. A second invocation reused and
reverified the saved proofs without recomputation.

This is a complete historical signed-curve solve and release-artifact check,
not a live site-clock or submission measurement. The separate public factor-base
construction costs remain 174.374 s and 1,139.988 s for Char3-97 and
Char3-163, respectively; they are excluded from the compute times above.
