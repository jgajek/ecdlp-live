# SS-192 singleton-targeted special-q pilot

The existing seven SS-192 relation archives have 50,648 distinct physical quadratic rows, but no nonzero full-divisor core. This pilot tried to connect them by selecting q ideals that occur exactly once in a prior row with just one ideal above the 100,000-prime factor base. Each new q-only row can then pair that previously singleton large-prime column. The deterministic [input list](q-ideals.json) contains the first 64 eligible *distinct prime norms* not used as q in the older batches, from 102,931 to 156,257; [anchors.json](anchors.json) records the source row for each. [The audit](audit.py) independently regenerates both lists from the pinned earlier archives.

The native executable was built from merged commit `daccdf2ba813b81caebed4fb36c689483c7afe2e` and had SHA-256 `0A68533F0A41C7D8B8A168CFBEE00C696B53B0EE957025B3D07586474C02BDDC`. The selected SS-192 base through 100,000 has embedded file SHA-256 `63F9893A421ABF7B8D4BF0463F904C5DC69CE57072BAFFBFB5BB198C489D6469` and polynomial digest `bbfce1e355433ce21a063b7cd31fe5081382537e233d823b6a45749c064c9f3b`. All three campaigns used eight CPU workers on the i9-14900K workstation while ECDLP-96 ran on the RTX 4090. The cofactor policy allowed one quadratic large prime per row, including forced q, up to `10^10`, with 100,000 cofactor-work units. The coordinate envelope was one million. These are **precomputation diagnostics**, not signed curve solves or performance benchmarks.

| Complete 64-q campaign | Planned positions | Audited rows | Already in prior archives | New physical rows | Large-prime-only core after combination | Full divisor core |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Rectangular radius 512](targeted-q.zip) | 33,172,075 | 49 | 48 | 1 | 242 | 0 |
| [Rectangular radius 1,024](targeted-q-r1024.zip) | 129,746,778 | 62 | 59 | 3 | 246 | 0 |
| [Quadratic-root radius 1,024](targeted-q-root-r1024.zip) | 129,498,849 | 60 | 57 | 3 | 246 | 0 |

The earlier large-prime-only core had 240 rows. The three genuinely new rows in the wider run each contain only its selected q above the base, so they make three prior anchor pairs survive large-prime peeling. The root-strip run found the same three new rows and adds no further distinct physical row to the wider campaign. Peeling **all** quadratic ideal columns, including the smaller factor-base ideals, still removes every row. Thus these data cannot produce a unit-class divisor word. Wider sampling of these 64 targets has very low new-row yield; the next SS-192 collection needs substantially better relation geometry, polynomial quality, or a coordinated method for connecting small ideal columns. This conclusion is about these audited rows, not a proof that SS-192 has no feasible native attack.

Native `sieve batch-status` replayed all 64 child journals in each campaign. `scripts/audit_q_selection.py` independently checked all three q plans and their physical envelopes. The independent `audit_children.py` checked every child journal and all 49, 62 and 60 rows, including exact norms, ideal roots, factor proofs, maps and checksums. The [pinned aggregate audit](audit.py) rechecks archive hashes, frames, physical duplicates, deterministic q selection, and both core counts. The historical v0.7.77 release lacked `--quadratic-only`; its attempted launch failed before creating a batch and is excluded.

| Archived artifact | SHA-256 |
| --- | --- |
| `q-ideals.json` | `53272A28C3FBBFBFB2D25163315025EB4B12322DA9E71714552DCB43960B3D01` |
| `anchors.json` | `78C931F50709AD82C131A5B730851091A96A6657F8ED0D0D84D8743297767C0A` |
| `targeted-q.zip` | `C0DB7D7DB7BE9A042EC5B0A37E5CFC487FE8B97182EE6F2CF71752438409E857` |
| `targeted-q-r1024.zip` | `7CB1CBC6BA14BBC15A14FB89D0938C0B039F5FEEAD7B41281FD4C9B8EBBA357E` |
| `targeted-q-root-r1024.zip` | `106E4A7E72AC6105FC677C576E1C6B09B314BC353B96BD1C5CE545ED95D0C75D` |

From the repository root, run `python docs/validation/ss192-targeted-q-2026-12-22/audit.py` to reproduce the aggregate counts directly from the ZIPs. To repeat native and independent mathematical checks, extract each ZIP to a separate directory and run the following for its contained `batch`, `batch-r1024`, or `batch-root-r1024` directory:

```powershell
ecdlp sieve batch-status PATH_TO_BATCH
python scripts/audit_q_selection.py PATH_TO_BATCH --q-ideals docs/validation/ss192-targeted-q-2026-12-22/q-ideals.json --jobs 64
python docs/validation/ss192-factor-base-q-2026-12-22/audit_children.py PATH_TO_BATCH --jobs 64 --rows EXPECTED_ROWS
```

Use `EXPECTED_ROWS` 49, 62 or 60 for the three campaigns respectively. The [three workstation runners](run.ps1) ([wider](run-wider.ps1), [root strip](run-root.ps1)) pin the exact input and binary hashes. They create separate resumable batch directories and do not submit a curve solution.
