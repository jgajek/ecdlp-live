# SS-192 factor-base special-q pilot

The earlier [SS-192 quadratic special-q campaigns](../ss192-quadratic-special-q-2026-12-22/README.md) produced many relations but no full-divisor dependency. Their above-base ideals were overwhelmingly singletons. This pilot asked whether using a special-q **inside** the verified factor base would avoid introducing a fresh above-base q ideal on each row. It reused the same selected polynomial and ordinary factor base through 100,000. The factor-base file transferred to the workstation had SHA-256 `31675B6D67E8985C4388CF4A1BA21DF63B1016883580512066F176D5435CEBB8`.

The native Windows CPU executable was built from commit `d640c0273e025abbbba752828988b8b116b116c5` and had SHA-256 `05BCD3FAEA09011E717D4D5E238D0BC39BC125DD36FFC8DDEA29F3AB01438175`. On the i9-14900K workstation, four CPU workers collected quadratic-only rows with radius and `b-max` 512, physical coordinate bound 1,000,000, proved large-prime bound `10^10`, and exact cofactor certification. The ECDLP-96 CUDA solve continued on the same machine. These are **precomputation diagnostics**, not actual curve solves or solve-time benchmarks.

| Campaign | Quadratic above-base primes allowed per row | q jobs | Planned positions | Audited rows | Unique physical rows | New versus prior archives |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [One large prime](q50000-100000-j4096-r512-lp1.zip), q in `[50000,100000]` | 1 | 4,096 | 2,138,957,700 | 23,596 | 18,440 | 18,396 |
| [Two large primes](q50000-60000-j64-r512-lp2.zip), first 64 q ideals | 2 | 64 | 33,587,200 | 6,126 | 6,114 | 6,086 |

The first 64 q jobs of the one-large-prime campaign produced 340 rows, all contained in the larger 4,096-job archive and in the two-large-prime pilot. Its other 5,786 accepted rows contain two above-base factors. Native `sieve batch-status` replayed every journal without error. The independent q-selection audit accepted both plans; the [independent relation auditor](audit_children.py) checked all 4,096 and 64 child journals, respectively, including exact norms, ideal roots, factor proofs, Schirokauer maps and journal checksums.

The [pinned full-divisor audit](audit.py) combines both pilots with the five earlier relation archives. After exact physical deduplication, **50,648** rows remain. Of **79,140** distinct quadratic ideals above the 100,000-prime factor base, **78,036** occur in only one row. Every row peels through an invertible singleton column; the residual full-divisor core is **zero**. Thus these saved rows cannot form a nonzero unit-class divisor word. Restricting the one-large-prime archive after collection to factors at most 200,000, one million, or 100 million also leaves a zero core, with only 496, 1,386, or 6,230 new unique rows, respectively. A tighter bound alone does not rescue this collection. This does not rule out a different polynomial, sieve geometry, or larger coordinated collection.

| Pinned archive | Bytes | SHA-256 |
| --- | ---: | --- |
| `q50000-100000-j4096-r512-lp1.zip` | 10,083,571 | `D9E76A6A2BA2CC2E7296D15ED76BAA3AEEE480BC72AAD490EF9C4D4E14F1C9A5` |
| `q50000-60000-j64-r512-lp2.zip` | 1,333,047 | `456512DA8F214E03B880DFCCB930EEA687CCF794608CE009449F01F213FC5951` |

From the repository root, `python docs/validation/ss192-factor-base-q-2026-12-22/audit.py` checks archive hashes, journal frames, row consistency, the complete quadratic divisor matrix, and the pinned counts. For a fresh independent mathematical audit, extract each ZIP into a separate scratch directory, then run the following commands with the extracted batch directories:

```powershell
ecdlp sieve batch-status path/to/q50000-100000-j4096-r512-lp1
python scripts/audit_q_selection.py path/to/q50000-100000-j4096-r512-lp1 --q-min 50000 --q-max 100000 --jobs 4096
python docs/validation/ss192-factor-base-q-2026-12-22/audit_children.py path/to/q50000-100000-j4096-r512-lp1 --jobs 4096 --rows 23596
ecdlp sieve batch-status path/to/q50000-60000-j64-r512-lp2
python scripts/audit_q_selection.py path/to/q50000-60000-j64-r512-lp2 --q-min 50000 --q-max 60000 --jobs 64
python docs/validation/ss192-factor-base-q-2026-12-22/audit_children.py path/to/q50000-60000-j64-r512-lp2 --jobs 64 --rows 6126
```

The two-large-prime archive was created from a stopped, fully audited workstation batch with normalized ZIP names and fixed member timestamps. Neither pilot produced a unit witness, certified field logs, or a signed SS-192 curve solution.
