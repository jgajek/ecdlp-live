# Borrowed SS-128 LLL basis rows

The rank-four exact LLL reducer used to clone the entire source basis row before every size reduction. The candidate borrows the earlier row and the mutable current row through disjoint slices, removing four `BigInt` clones without changing the integer arithmetic. The [one-change patch](candidate.patch) and [four-case runner](run.ps1) identify the experiment.

Both binaries completed original signed SS-128 solves on the i9-14900K RTX 4090 workstation while the ECDLP-96 CUDA search was active. The baseline is the published v0.7.76 Windows CPU executable; the candidate is commit `49840e6f`. Each case used 16 workers pinned to P-core logical CPUs (`0x0000ffff`), the same certified field-log bundle, and a fresh copy of the same generator-only forest. Run order was baseline/candidate for December 20 UTC and candidate/baseline for December 21 UTC. Certified field-log construction and preloaded log replay were outside the target-search proof timer.

| Original signed target | Baseline trials / proof time | Candidate trials / proof time | Target trials/s, baseline → candidate | Gain | Lattice basis ns/trial change |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2026-12-20 | 3,093,719 / 13.194 s | 3,090,327 / 13.046 s | 234,479 → 236,879 | +1.024% | −0.341% |
| 2026-12-21 | 2,502,082 / 10.815 s | 2,508,370 / 10.592 s | 231,353 → 236,817 | +2.362% | −2.275% |

The [manifest](manifest.json) pins the source and executable hashes, runner, forest, logs and transferred evidence archive. It records both the original Windows runner hash and the LF-normalized repository copy. Each case retains its signed [proof](2026-12-20/baseline/proof.json), native telemetry and result record. Run `python scripts/audit_ss128_row_borrow_2026_12_21.py --binary path/to/ecdlp` from the repository root to recheck all four proofs against the original signed targets, hashes, independent ECDSA verification and native proof verification. `--require-matching-binary` additionally requires the exact candidate executable.

This two-target throughput comparison is not a solve-time distribution. Different collision lengths determined the individual proof times. The four historical proofs were not resubmitted.
