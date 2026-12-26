# Char3-163 signed descent profile, December 26 UTC

Three complete 32-thread CPU solves on the i9-14900K / RTX 4090 workstation
reused the original signed target of accepted [site proof #4026](https://ecdlp.live/proof/4026).
The RTX 4090 continued building the separate ECDLP-96 public table. The
profiled executable used v0.7.101 source with only the local bridge's
preexisting verbose timing flag enabled; [`profile.patch`](profile.patch)
records that one-line diagnostic change. The credited third-party QPA solver
and proof pipeline were unchanged. Profile binary SHA-256:
`4638412af0d04473d087b50fffa9a5d4cfd9986def4dd179f79b82394fd3c585`.
These retrospective proofs were verified and **not resubmitted**.

| Signed solve | Full compute | Layer 1 | Layer 2 | Layer 3 | Degree-two calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Trial 1 | 15.762 s | 1.53 s | 4.93 s | 9.03 s | 473,135 |
| Trial 2 | 15.424 s | 1.53 s | 4.48 s | 9.15 s | 474,328 |
| Trial 3 | 15.214 s | 1.52 s | 4.21 s | 9.22 s | 463,804 |
| **Median** | **15.424 s** | **1.53 s** | **4.48 s** | **9.15 s** | **473,135** |

Layer 3 consumed about 59% of median full compute time. The backend also
reported 212,607–218,134 successful `q27` degree-two routes per solve. These
counters include recursive calls and are not a disjoint partition of the
degree-two total. This points the next optimization toward measuring the
degree-two routes inside Layer 3; the earlier Layer 1 counter candidate had
[no end-to-end gain](../char3-l1-counter-2026-12-26/README.md). Phase times are
rounded to hundredths by the native logger, and these three solves share one
signed target. They do not predict a future target's result.

[`raw-results.json`](raw-results.json), three signed proofs, and three stdout
logs are archived with the exact [`run.ps1`](run.ps1) harness. The logs use
portable LF line endings; the audit reconstructs the captured CRLF bytes to
verify the harness hashes.
The zero-context profile patch applies with
`git apply --unidiff-zero profile.patch`. Check hashes, phase counts, accepted
target identity, medians, and each native proof with:

```powershell
python docs/benchmarks/char3-phase-profile-2026-12-26/audit.py --binary target/release/ecdlp.exe
```

The [original QPA contributor's MIT license and credit](../../../third_party/gevermann/README.md)
remain intact.
