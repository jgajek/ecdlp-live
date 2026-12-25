# Char3-97 CPU thread sweep on the RTX 4090 workstation

Five complete, signed solves of the **same December 25, 2026 UTC** `char3-97` target (round `35117812`, handle `jgajek`) compared CPU thread counts on the Windows 11 x64 workstation with an Intel Core i9-14900K. The RTX 4090 was not used by this native characteristic-three QPA solver. The input was the site's signed beacon, and each saved proof passed `ecdlp verify`. These historical solves were not submitted again.

| CPU threads | Solver compute | Local invocation wall | Proof |
| ---: | ---: | ---: | --- |
| 8 | 4.544 s | 4.719 s | [proof](char3-97-t8-proof.json) |
| 12 | 3.629 s | 3.725 s | [proof](char3-97-t12-proof.json) |
| **16** | **2.730 s** | **2.824 s** | [proof](char3-97-t16-proof.json) |
| 20 | 2.990 s | 3.083 s | [proof](char3-97-t20-proof.json) |
| 24 | 3.217 s | 3.308 s | [proof](char3-97-t24-proof.json) |

The official v0.7.94 Windows CUDA archive supplied `ecdlp.exe`, though this route runs on the CPU. The executable SHA-256 was `27F28A86490F77905849C26F28F1F0E13FF2E38FBD0DBC06716625ACDB545343`. All runs used the same prebuilt public factor-base file (SHA-256 `ED97512128662E2A21BE415962243D91DEF810DFD3DEDD5EDFFCB31859F222C4`) and generator-log sidecar (SHA-256 `C34E7940BA73296EDD81EFAF9ABA0E2677E6AA606B8E5FE035F1998CFE836D82`). The invocation set `--backend auto`, `--preload-field-logs`, `--field-logs` to that pinned factor base, and `--threads` to the indicated count. [Machine-readable results](results.jsonl) preserve the local wall measurements. Public factor-base construction and certification are excluded from the times above.

Sixteen threads was fastest in this five-run comparison and is already the production sprint setting. The sprint now attempts `char3-97` before `char3-163` to give the shorter solve its earliest site submission opportunity. These local solve times do not measure beacon delivery or site submission. The QPA route incorporates [Gunnar Evermann's outside contribution](../../char3-qpa.md).
