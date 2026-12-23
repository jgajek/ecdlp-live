# SS-128 fifth batch with the full fourth-batch source

The earlier q4 certificate retained 50,081 relation rows, including unresolved equations. Compacting it to 14,346 witness rows before adding the fifth special-q batch produced 16,846 certified ideal logarithms. The new `sieve extend-field-logs --compact-output` path instead derived from the full q4 certificate and the same stopped q5 batch, then published only the final witnesses. It checked 64,312 coalesced physical rows and retained 17,094, yielding **248 additional certified logs** (136 on side 0 and 112 on side 1). Every one of the earlier 16,846 logs has the same value in the new map; there are no conflicts. See [the map comparison](log-map-comparison.json).

The compact joined certificate is 19,393,599 bytes, SHA-256 `7d49579202466c1aff0d920a0e3c599fdb762c8ec3fd1cc5d2fe4a11de005640`. It is self-contained and still meets the ordinary 64 MiB, one-million-term published-certificate limits. The intermediate verified derivation was allowed up to 128 MiB and two million terms, within the unchanged 100,000-row limit. The released v0.7.88 compact-first q5 certificate has 16,846 logs, 19,118,517 bytes and SHA-256 `70406f7c6586536dd9990ee5c74ef7012893af5d593c81b072fbe0fda634186d`. Neither large certificate is committed to this repository. The new one passed native replay and the independent [extension audit](certificate-audit.json) against pinned base record `59190a13d5a4b9b540ae4c6e9345e68becf921c15b3bd6d04ac0866d8e135283`.

The RTX 4090 workstation then completed eight **original signed** SS-128 solves on four archived targets, alternating the q5 control and joined certificate. The same candidate CPU executable (SHA-256 `a5b369fc88644ee49c684d66717562bfe3bfd2d342634f5915788ce02e47d84f`) handled both arms. Each used 16 workers on P-core logical CPUs 0–15, a fresh generator-only descent cache and ten million allowed trials. Certified-log replay finished before the target timer. The ECDLP-96 CUDA public-table build ran concurrently. Times are proof `compute_ms`; certificate construction and replay are excluded.

| Signed round | q5, 16,846 logs | Joined, 17,094 logs | Joined change | Target trials, q5 → joined |
| --- | ---: | ---: | ---: | ---: |
| 2026-12-20 | 9.382 s | 9.558 s | 1.88% slower | 2,562,160 → 2,567,104 |
| 2026-12-21 | 1.671 s | 1.631 s | 2.39% faster | 431,724 → 419,948 |
| 2026-12-22 | 18.974 s | 19.099 s | 0.66% slower | 5,121,291 → 5,112,203 |
| 2026-12-23 | 1.675 s | 1.655 s | 1.19% faster | 431,520 → 426,656 |

All eight proofs passed native verification on the workstation and the independent original-curve/ECDSA audit. [The results manifest](results.json) pins every proof and solver-log hash; `python scripts/audit_ss128_qfifth_full_2026_12_23.py` reproduces the manifest from the archived files here. [The guarded run script](run.ps1) pins the exact binary, certificates, base forest and signed targets. The four-target result is mixed, so the December 24 live preloader remains on the smaller audited q4 certificate. The archived targets were not resubmitted.
