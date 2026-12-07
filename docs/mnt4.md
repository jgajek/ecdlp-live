# Native MNT4-126 pairing reduction

The development client can map an MNT4-126 public point into a multiplicative group in a degree-four finite field. It saves and verifies both the curve generator's image and the target's image. Recovering the target image's logarithm relative to the generator image would recover the original curve scalar. The finite-field solver and its TNFS pipeline remain outstanding; ordinary participation continues to use curve rho.

Use a compressed MNT4 point with `--target`, or choose a known hexadecimal scalar for a component check:

```powershell
./ecdlp.exe sieve mnt4-pairing --scalar 11 --out mnt4.json
./ecdlp.exe sieve verify-mnt4-pairing mnt4.json
python scripts/audit_mnt4_pairing.py mnt4.json
```

Here `11` means hexadecimal 17. The packaged `fixtures/mnt4-pairing.json` records this known-scalar example. It is a mathematical component certificate; there is no daily beacon or participant signature. `--target` accepts a 17-byte compressed point, including its prefix, as 34 hexadecimal characters. Scalar input must be canonical lowercase hex in `1..r-1`. Output files are never overwritten, unknown certificate fields are refused, and verification input is bounded to 64 KiB.

## What is proved

Parameters are bound to the published MNT4-126 curve in the pinned upstream catalog. The field characteristic and subgroup order have native Pocklington certificates in `fixtures/mnt4-characteristic-prime.json` and `fixtures/mnt4-subgroup-prime.json`. Replay them with `sieve verify-cofactor` and `scripts/audit_cofactor.py`. The pairing artifact itself uses the fixed catalog parameters.

The field is `Fp[v]/(v^4-7)`. The implementation verifies `p=1 mod 4` and that 7 is a nonsquare. These facts prove both quadratics in the tower `u^2=7`, `v^2=u` irreducible. Fixed-width Montgomery coefficients and a Karatsuba tower implement arithmetic. Frobenius is evaluated by precomputed base-field multipliers; tests compare it with independent exponentiation.

The curve has prime order `r` over `Fp`. Native checks include generator membership, the Hasse bound and uniqueness of its order multiple in the Hasse interval. The Frobenius trace determines the exact extension curve order over `Fp^4`, whose r-primary factor is exactly `r^2`. A bounded deterministic point search multiplies by the remaining cofactor and applies `pi-1` to construct G2.

Every saved G2 point must satisfy the curve equation, `[r]Q=O`, and **`pi(Q)=[p]Q`**. The last condition matters: G1 also consists of order-r points. Choosing both arguments in G1 makes this pairing degenerate. These are the distinct Frobenius eigenspaces described in the [pairing-friendly curves draft](https://datatracker.ietf.org/doc/draft-irtf-cfrg-pairing-friendly-curves/16/#section-2.2).

Native Miller evaluation retains the tangent/chord factors and removes vertical denominators only after checking `pi^2(x)=x` and `pi^2(y)=-y` on G2. Each removed denominator belongs to `Fp^2`, so the easy exponent `p^2-1` annihilates it. Final exponentiation splits as `(p^2-1)*((p^2+1)/r)`. The result must be nonidentity and killed by r, and verification replays both saved images. Tests compare denominator elimination and the split exponent with full reference calculations and check bilinearity in both arguments.

The Python auditor uses flat convolution modulo `v^4-7`, polynomial Euclidean inverses, affine curve arithmetic, direct Frobenius powers, a trace recurrence, full Miller denominators and the full final exponent. It independently rejects wrong eigenspaces, changed orders/images, noncanonical values and malformed fields. [Validation evidence](validation-mnt4.json) records the tested scope.

## Remaining work

This is a reduced Tate pairing baseline. Projective Miller formulas, twist compression, optimal ate loops, native TNFS polynomial/tower selection, units, relation collection, sparse linear algebra and descent remain required for the fastest practical attack. The reduction does not establish a full-size solve or a performance comparison with external solvers. MNT4-126 has no CUDA or cluster worker backend yet; the catalog keeps `pairing_nfs:false` and `mov_supported:false`.
