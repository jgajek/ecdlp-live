# Exact bounded quotient in SS-128 quartic lattice rounding

The rank-four LLL reducer rounds integer Gram-Schmidt quotients to the nearest integer. For quotients within 20 bits, the candidate estimates the quotient from the leading 64 denominator bits, multiplies back against the **full** integers, and accepts it only after checking that the exact remainder lies in `[0, denominator)`. Any unconfirmed estimate uses the existing exact `div_rem` path. Half-way ties still round toward zero. The [candidate patch](candidate.patch) and [four-case runner](run.ps1) identify the change and experiment.

Both executables completed original signed SS-128 solves on the i9-14900K RTX 4090 workstation while the ECDLP-96 CUDA solve was active. The baseline is the published v0.7.75 Windows CPU executable; the candidate is commit `7f010233`. Each case used 16 workers pinned to the P-core logical CPUs (`0x0000ffff`), the same certified field-log bundle, and a fresh copy of the same generator-only forest. Run order was baseline/candidate for December 20 UTC and candidate/baseline for December 21 UTC. Certified field-log construction and each run's preloaded log replay were outside the target-search proof timer.

| Original signed target | Baseline trials / proof time | Candidate trials / proof time | Target trials/s, baseline → candidate | Gain | Lattice basis ns/trial change |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2026-12-20 | 3,114,727 / 13.503 s | 3,096,855 / 13.134 s | 230,669 → 235,789 | +2.220% | −2.203% |
| 2026-12-21 | 2,505,874 / 10.869 s | 2,516,402 / 10.736 s | 230,552 → 234,389 | +1.664% | −1.505% |

The [manifest](manifest.json) pins source and executable hashes, the runner, forest, logs and transferred archive. Each case retains its signed [proof](2026-12-20/baseline/proof.json), native telemetry and result record. Run `python scripts/audit_ss128_bounded_quotient_2026_12_21.py --binary path/to/ecdlp` from the repository root to recheck all four proofs against the original signed targets, their hashes, independent ECDSA verification and native proof verification. `--require-matching-binary` additionally requires the exact candidate executable.

This is a two-target throughput comparison, not a solve-time distribution. Different collision lengths determined the individual proof durations. The four historical proofs were not resubmitted.
