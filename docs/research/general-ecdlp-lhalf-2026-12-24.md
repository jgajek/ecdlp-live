# December 2026 general ECDLP preprints: implementation decision

The [Zhang preprint](https://hexagonmath.org/2612.02490v1) claims a deterministic general-curve bound of `L_q[1/2, sqrt(12)]`. Its author distinguishes this explicit construction from a Lean theorem for a different algorithm with an unspecified positive constant, and says the explicit construction has no end-to-end formal verification. The [Kiltz follow-up](https://hexagonmath.org/2612.03048v1) claims `L_ell[1/2, 2]` when the base point has known prime order `ell` and the field-size condition holds. The follow-up describes substantial hidden constants and says it is not practical for P-256 or secp256k1. Both records disclose primarily AI-generated text and no part both checked and understood by a human. A [separate formalization and cost review](https://hexagonmath.org/pdf/2612.03686v1) finds that the Lean theorem does not certify either explicit constant; its finite tests leave the fourfold summation theorem unverified.

For orientation, the table evaluates **only the leading term** `c sqrt(ln n ln ln n) / ln 2` at `n=2^b`. It is not a runtime estimate: the `o(1)` term, hidden constants, arithmetic costs, and setup dominate at these sizes. The rho column is the idealized square-root work exponent before orbit and parallelism gains. For the general proposals, field size and subgroup size are both assumed close to `2^b`; this does not cover unusual field/subgroup ratios.

| Size `b` | Rho exponent | Zhang leading exponent | Kiltz leading exponent |
| ---: | ---: | ---: | ---: |
| 80 | 40.0 | 74.6 | 43.1 |
| 96 | 48.0 | 83.5 | 48.2 |
| 128 | 64.0 | 99.7 | 57.6 |
| 256 | 128.0 | 151.5 | 87.5 |

**Decision:** do not replace or delay the native CPU/CUDA rho and public-table work for the practical 80/96-bit curves. Even ignoring all overhead, the claimed Kiltz leading term is roughly equal to rho at 96 bits, and Zhang's is much larger. A small native correctness prototype may be useful for independent research, but it does not count as a competitive solver. Any production route would need an explicit executable algorithm, independently checked small-field solutions, measured total cost including precomputation and memory, and complete signed site solves faster than the established backend on the same workstation. No such evidence is available in these preprints.
