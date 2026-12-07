# Native MNT4-126 pairing reduction

The development client can map an MNT4-126 public point into a multiplicative group in a degree-four finite field. It saves and verifies both the curve generator's image and the target's image. Recovering the target image's logarithm relative to the generator image would recover the original curve scalar. A signed ate pairing is the default; `--pairing tate` retains the earlier Tate method. The finite-field solver and its TNFS pipeline remain outstanding; ordinary participation continues to use curve rho.

Use a compressed MNT4 point with `--target`, or choose a known hexadecimal scalar for a component check:

```powershell
./ecdlp.exe sieve mnt4-pairing --scalar 11 --out mnt4.json
./ecdlp.exe sieve verify-mnt4-pairing mnt4.json
python scripts/audit_mnt4_pairing.py mnt4.json
```

Here `11` means hexadecimal 17. The packaged `fixtures/mnt4-ate-pairing.json` records the ate example; `fixtures/mnt4-pairing.json` retains the earlier Tate example. These are mathematical component certificates; there is no daily beacon or participant signature. `--target` accepts a 17-byte compressed point, including its prefix, as 34 hexadecimal characters. Scalar input must be canonical lowercase hex in `1..r-1`. Output files are never overwritten, unknown certificate fields are refused, and verification input is bounded to 64 KiB.

Tate certificates retain schema `ecdlp-participant/mnt4-pairing/v1` and their exact earlier interpretation. Ate certificates use `/v2` with `pairing:"ate"`. The methods produce different images of the same curve points. Use the generator and target images from the same declared normalization. Verification refuses mismatched schemas and selectors.

## What is proved

Parameters are bound to the published MNT4-126 curve in the pinned upstream catalog. The field characteristic and subgroup order have native Pocklington certificates in `fixtures/mnt4-characteristic-prime.json` and `fixtures/mnt4-subgroup-prime.json`. Replay them with `sieve verify-cofactor` and `scripts/audit_cofactor.py`. The pairing artifact itself uses the fixed catalog parameters.

The field is `Fp[v]/(v^4-7)`. The implementation verifies `p=1 mod 4` and that 7 is a nonsquare. These facts prove both quadratics in the tower `u^2=7`, `v^2=u` irreducible. Fixed-width Montgomery coefficients and a Karatsuba tower implement arithmetic. Frobenius is evaluated by precomputed base-field multipliers; tests compare it with independent exponentiation.

The curve has prime order `r` over `Fp`. Native checks include generator membership, the Hasse bound and uniqueness of its order multiple in the Hasse interval. The Frobenius trace determines the exact extension curve order over `Fp^4`, whose r-primary factor is exactly `r^2`. A bounded deterministic point search multiplies by the remaining cofactor and applies `pi-1` to construct G2.

Every saved G2 point must satisfy the curve equation, `[r]Q=O`, and **`pi(Q)=[p]Q`**. The last condition matters: G1 also consists of order-r points. Choosing both arguments in G1 makes this pairing degenerate. These are the distinct Frobenius eigenspaces described in the [pairing-friendly curves draft](https://datatracker.ietf.org/doc/draft-irtf-cfrg-pairing-friendly-curves/16/#section-2.2).

Native Miller evaluation retains the tangent/chord factors and removes vertical denominators only after checking `pi^2(x)=x` and `pi^2(y)=-y` on G2. Each removed denominator belongs to `Fp^2`, so the easy exponent `p^2-1` annihilates it. Final exponentiation splits as `(p^2-1)*((p^2+1)/r)`. The result must be nonidentity and killed by r, and verification replays both saved images. Tests compare denominator elimination and the split exponent with full reference calculations and check bilinearity in both arguments.

The Python auditor uses flat convolution modulo `v^4-7`, polynomial Euclidean inverses, affine curve arithmetic, direct Frobenius powers, a trace recurrence, full Miller denominators and the full final exponent. It independently rejects wrong eigenspaces, changed orders/images, noncanonical values and malformed fields. [Tate validation evidence](validation-mnt4.json) records the earlier baseline.

## Signed ate pairing

Write `T=p-r=-8261653936315654576`. This curve satisfies `r=T^2+1` and `p=T^2+T+1`. The ate pairing evaluates a Miller function with G2 as its running point and G1 as its evaluation point. The absolute loop integer has 63 bits; its nonadjacent signed representation has 64 digits, giving 63 doublings and 23 additions.

The native loop operates on the quadratic twist with Jacobian coordinates. It uses no inversions inside the Miller loop. Each line differs from its affine counterpart only by a checked subfield factor, which final exponentiation annihilates. Negative signed digits contribute `f_-1,Q=1/v_Q`; these vertical factors also belong to `Fp^2`. The overall negative loop requires `f_-m,Q=1/(f_m,Q*v_[m]Q)`. After final exponentiation the native implementation applies Frobenius squared to obtain the inverse. It also checks the projective endpoint against `[-p]Q` before applying that sign correction.

For this MNT family, the [ate/Tate compatibility formula](https://docs.magma-maths.org/v2.30-1/ArithmeticGeometry/EllipticCurvesOverFiniteFields/pairings.html) gives `Ate(Q,P)^(2*T)=Tate(Q,P)` in the r-th roots of unity. The independent auditor verifies ate images by replaying the **full r-bit reverse Tate loop**, with all denominators and the full final exponent. It does not replay the native short projective loop. The fixture was also constructed independently with a signed affine Miller loop including the negative-loop vertical correction. Native tests check homogeneous rescaling, doubled/inverse/identity additions, bilinearity in both arguments and exact signed-digit reconstruction.

Compare the implementations on your CPU:

```powershell
./ecdlp.exe sieve benchmark-mnt4 --iterations 1000 --repeats 6
```

The benchmark alternates Tate/ate order between repeats and uses the same three known target points. Every timed call includes original-point membership and output-order checks. Tower/G2 setup, target derivation and untimed preflight have separate costs. The paired samples reuse the verified context; certificate creation/replay and CLI startup are outside those samples. See [ate validation and measured scope](validation-mnt4-ate.json). These measurements compare this client's native implementations; they do not establish complete TNFS throughput or an external state-of-the-art speedup.

## Local measurements

On an Intel Core Ultra 7 155H (Windows x64, one pairing thread), the final release binary produced these median latencies:

| Measured operation | Tate | Signed ate |
| --- | ---: | ---: |
| Checked pairing with a reused context | 3.36 ms | 0.58 ms |
| Complete certificate creation in a fresh CLI process | 33.79 ms | 21.97 ms |
| Certificate replay in a fresh CLI process | 20.88 ms | 14.71 ms |

The paired test used six samples of 1,000 calls per method, alternating order. CLI measurements used eight fresh processes per method with warmed OS caches and included serialization, file I/O and process startup. Every produced certificate passed independent replay. No other client build or test job was active during measurement, and CPU affinity was not pinned. These are measurements of the two local implementations on one machine, with all raw samples and the binary hash in the validation record.

## Remaining work

The signed projective ate path supplies a faster pairing component on the measured CPU. Further pairing comparisons and tuning, native TNFS polynomial/tower selection, units, relation collection, sparse linear algebra and descent remain required for the fastest practical attack. The reduction does not establish a full-size solve or a performance comparison with external solvers. MNT4-126 has no CUDA or cluster worker backend yet; the catalog keeps `pairing_nfs:false` and `mov_supported:false`.
