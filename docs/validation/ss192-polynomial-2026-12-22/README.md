# SS-192 polynomial and relation-connectivity pilot

The published v0.7.77 Windows CPU executable (SHA-256 `D48F80797269CDEA66FD65F7DD0D5C3D29C62F3C29198120E9237C4FDFCDED95`) searched the same cyclotomic conjugation family used by the native SS solver. The search used radius 4, prime bound 2,000, sample radius 32,768, 1,024 samples and seed 17. All 24 candidates passed exact polynomial verification. The [selected certificate](selected.json) has heuristic score 85.222310, versus 85.555004 for the default polynomial; lower is better. The [complete selection report](selection.json) passed `python scripts/audit_polynomial_search.py selection.json selected.json`, including independent candidate enumeration, scoring and exact polynomial checks. The selected certificate also passed `ecdlp sieve verify-fp2`. Its canonical polynomial digest is `bbfce1e355433ce21a063b7cd31fe5081382537e233d823b6a45749c064c9f3b`.

Both polynomials then received independently verified ordinary factor bases through 100,000. The selected base has 9,536 quartic and 9,520 quadratic ordinary ideals; the default has 9,536 and 9,660. Native collection covered the **same complete 33,558,528-position grid** with radius and `b-max` 4,096, quadratic exceptional arithmetic, two large primes per side and bound `10^10`. Each journal resumed once after the initial 10,000-row cap. A second selected-polynomial journal used bound `10^8` on that same grid. Native `verify-relations` and the independent `scripts/audit_relations.py` passed every journal and row.

| Polynomial and large-prime bound | Verified rows | Rows without above-base primes | Raw auxiliary 2-core rows |
| --- | ---: | ---: | ---: |
| Default, `10^10` | 12,468 | 0 | 0 |
| Selected, `10^10` | 13,628 | 2 | 2 |
| Selected, `10^8` | 1,670 | 2 | 2 |

The selected polynomial produced **9.30% more accepted rows** than the default on this fixed grid. The [raw-incidence diagnostic](raw_connectivity.py) counts each above-base `(side, prime, root)` as an auxiliary ideal and iteratively removes rows containing a unique auxiliary. We ran it after the independent mathematical audits; the diagnostic does not validate journals itself. Its 2-core is **not** a log-rank certificate: it omits Frobenius folding, unit corrections and equation normalization. The tiny raw cores show why row count alone does not justify scaling either ordinary-grid campaign. Tightening the large-prime bound did not increase the raw core. Targeted special-q collection, a certified unit projection, full-rank ideal logs and individual descent remain necessary. This pilot produced **no curve solve** and is excluded from the actual-curve benchmark table.

The same tagged v0.7.77 CPU executable also repeated the certified polynomial search at the maximum supported radius **16**, retaining the same prime bound, sample radius, sample count and seed. Its [complete report](selection-r16.json) contains **320** exactly verified candidates. Independent `audit_polynomial_search.py` replay accepted the report and selected the **same certificate byte for byte** as the radius-four search, with score 85.222310 and canonical digest `bbfce1e355433ce21a063b7cd31fe5081382537e233d823b6a45749c064c9f3b`. The workstation report SHA-256 is `0410C4F91CE34F8F150D62814C5E495685DDF5FA918D580A773FB31362EB63BA`; the transferred copy matches. Expanding this particular conjugation-family search therefore found no better scored candidate. The heuristic is not an exact prediction of relation yield, and the result does not establish an optimum outside this bounded family. Improving SS-192 collection now calls for a different polynomial family, scoring method or relation strategy rather than another radius increase in this search.

The [matched-grid archive](matched-grid4096.zip) contains both complete `10^10` journals; the [tight-bound archive](selected-grid4096-lp100m.zip) contains the selected `10^8` journal. Each journal embeds its complete factor base and polynomial certificate. The four archived file SHA-256 hashes are:

| File | SHA-256 |
| --- | --- |
| `selected.json` | `787980E9BDBE0C7558A17508D78FC9A7EFC3D2093A72E84371603EAB3241FA60` |
| `selection.json` | `70477D707A3B2958E82617304BBD22144C0163C88269874F1BE00AF2A0540452` |
| `matched-grid4096.zip` | `129AAEB3D9E7CB2D715C49F06C4A315D5ED46F3B0335E6F1FED4794D316F` |
| `selected-grid4096-lp100m.zip` | `C0D58BF99C89093FB9ABA40EA4EE5E70B8FF244D1810556963E06918EEA48754` |

To repeat the independent checks from the repository root, expand both archives into a fresh directory such as `target/ss192-audit`, then run:

```powershell
python scripts/audit_polynomial_search.py docs/validation/ss192-polynomial-2026-12-22/selection.json docs/validation/ss192-polynomial-2026-12-22/selected.json

python scripts/audit_polynomial_search.py docs/validation/ss192-polynomial-2026-12-22/selection-r16.json docs/validation/ss192-polynomial-2026-12-22/selected.json
python scripts/audit_relations.py target/ss192-audit/baseline-grid4096
python scripts/audit_relations.py target/ss192-audit/selected-grid4096
python scripts/audit_relations.py target/ss192-audit/selected-grid4096-lp100m
python docs/validation/ss192-polynomial-2026-12-22/raw_connectivity.py target/ss192-audit
```
