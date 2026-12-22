# SS-192 quadratic-only special-q pilot

This pilot exercised the new native quadratic-only special-q collector on the selected SS-192 polynomial and ordinary factor base through 100,000. The Windows release-mode prototype executable had SHA-256 `1B63B6F16D93421A2D5524BD017EF624A98BAA4E932C27BBCA001BC8045A5571`. Every saved relation embeds or references the exact polynomial and factor base. Each child journal completed its planned lattice and passed native `batch-status` replay plus the independent `scripts/audit_relations.py`; each batch's ideal selection passed `scripts/audit_q_selection.py`.

All campaigns used quadratic-side ordinary special-q ideals, shared factor-base storage, a 600-second invocation budget, physical coordinate bound 1,000,000 and large-prime bound `10^10`. The first three used 16 CPU workers; the fourth used eight. The first and third selected the first 256 generated roots in `[100001, 200000]`, with radius and `b-max` 512. The physical-bound fitter shortened two child strips; the plan contains **134,303,700** positions. The middle frontier campaign targeted 110 previously seen above-base ideals of prime at most one million, with the same maximum geometry; four strips were shortened and the plan contains **56,696,850** positions. The frontier list is [archived](selected-unit-frontier-q1.json).

| Campaign | Maximum large-prime factors on quadratic side, including forced q | Verified rows | Unique physical rows within campaign | Raw auxiliary 2-core rows |
| --- | ---: | ---: | ---: | ---: |
| [First 256 q jobs](selected-unit-qbatch256-r512-fit-lp10b.zip) | 2 | 1,526 | 1,526 | 0 |
| [110-ideal frontier](selected-unit-frontier-q1-batch.zip) | 2 | 704 | 704 | 0 |
| [Same 256 q jobs](selected-unit-qbatch256-r512-fit-lp3.zip) | 3 | 24,586 | 24,558 | 0 |
| [Repeated-ideal frontier, 142 q jobs](selected-unit-repeated-frontier-q2-fg.zip) | 2 | 810 | 810 | 0 |

After deduplicating by exact physical `(a,b)` and complete row value, the earlier [534-row quadratic-only grid](../ss192-units-2026-12-22/README.md) plus the first batch has 2,058 unique rows and a raw auxiliary 2-core of **4**. Adding the frontier gives 2,664 unique rows and the same core; 100 input rows duplicate already collected physical rows. Combining the grid with the three-factor batch gives 25,090 unique rows and still the same core of four no-large-prime rows. Three-factor tolerance creates many valid rows but no connected gain in this pilot.

The [raw-incidence diagnostic](raw_connectivity.py) counts above-base `(side, prime, root)` ideals and iteratively removes rows containing a singleton. Run it **after** the mathematical audits. It omits Frobenius folding, unit corrections and equation normalization, so its core is not a unit-class or logarithm-rank certificate.

The fourth campaign selected 142 above-base ideals from the three-factor rows: each appeared at least twice, had prime in `(200000, 1000000]`, and was absent from the earlier frontier list. Its exact [input list](selected-unit-repeated-frontier-q2.json) selected all 142 ideals. Eight CPU workers completed 70,198,150 planned positions. Native `batch-status`, independent `scripts/audit_q_selection.py`, and independent `scripts/audit_relations.py` on all 142 children accepted the plan and all 810 rows.

The stronger [full-divisor diagnostic](full_divisor_core.py) reads **all five** pinned relation archives (the earlier grid and all four batches) directly, verifies their SHA-256 hashes and journal-frame checksums, removes exact physical duplicates, and includes **every** quadratic ideal plus the common denominator ideal `J` in the unit-class matrix. All 26,506 unique rows peel through singleton columns with coefficients invertible modulo the declared SS-192 subgroup order; the residual core is **zero**. Therefore these specific audited rows admit no nonzero full-divisor unit-class word, even if a multi-source certificate builder were added. This is a necessary-kernel result for this data set, not a rank statement about future collections or a complete field-log system. To reproduce it without extracting archives, run `python docs/validation/ss192-quadratic-special-q-2026-12-22/full_divisor_core.py` from the repository root. `unit-class` currently accepts a single journal, not a combined batch. No unit witness, field-log bundle or original curve solve was produced. These are precomputation diagnostics and are excluded from solve-time benchmarks.

The same pinned audit shows why simply accepting more large primes did not help. The combined rows contain **49,840** distinct quadratic ideals above the 100,000-prime factor base, of which **49,122** occur in only one row. **22,784** of the 26,506 unique rows contain at least two such singleton ideals. Each singleton is a column that forces its row's coefficient to zero in a divisor dependency. Future collection needs repeated above-base ideals and connected rows, not just a larger count of independently smooth rows. These counts describe only the archived campaigns and do not predict the yield of a different sieve geometry or polynomial family.

The six archived file SHA-256 hashes are:

| File | SHA-256 |
| --- | --- |
| `selected-unit-qbatch256-r512-fit-lp10b.zip` | `BC5EB97E04942108FFC259B8F34FFB6BFBC4563EB07FA2D06698B98CF7DD1E80` |
| `selected-unit-frontier-q1.json` | `ACCA54BF3D2AC28EB55026C7D6769CF29F2EF94D1277E096BE4CBE30C5AC868A` |
| `selected-unit-frontier-q1-batch.zip` | `51171ED9E9AEC7B9A74E8DB85FF1410DCC97DC68CB0413F2532CD8E5689B2DD0` |
| `selected-unit-qbatch256-r512-fit-lp3.zip` | `787A6D9D93A48406B267CEABCC6439BE7E00351FB93478D5F3673CDF777140F5` |
| `selected-unit-repeated-frontier-q2.json` | `601DC92EA2A8ED8AC6B0689E8517FF3BFBC1CF7044B393A6155E879F509A1585` |
| `selected-unit-repeated-frontier-q2-fg.zip` | `C3736073BBC5B3F82E49BD5733919D82DBAB23916318C67AA2187A9D236EC456` |

To reproduce the audits, expand these four archives and the earlier `selected-units-grid4096-lp100m.zip` into separate child folders under one scratch directory. Run native `sieve batch-status` on each batch, `python scripts/audit_relations.py` on **every** batch child and the grid, then:

```powershell
python scripts/audit_q_selection.py path/to/selected-unit-qbatch256-r512-fit-lp10b --q-min 100001 --q-max 200000 --jobs 256
python scripts/audit_q_selection.py path/to/selected-unit-qbatch256-r512-fit-lp3 --q-min 100001 --q-max 200000 --jobs 256
python scripts/audit_q_selection.py path/to/selected-unit-frontier-q1-batch --q-ideals docs/validation/ss192-quadratic-special-q-2026-12-22/selected-unit-frontier-q1.json --jobs 110
python scripts/audit_q_selection.py path/to/selected-unit-repeated-frontier-q2-fg --q-ideals docs/validation/ss192-quadratic-special-q-2026-12-22/selected-unit-repeated-frontier-q2.json --jobs 142
python docs/validation/ss192-quadratic-special-q-2026-12-22/raw_connectivity.py path/to/scratch path/to/selected-units-grid4096-lp100m
```
