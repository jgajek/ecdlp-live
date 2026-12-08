# Quadratic exceptional ideals: design and test oracle

This is a design for the next native arithmetic change. **The collector still rejects these exceptional factors.** The accompanying Python oracle checks local valuation formulas against independent p-adic lifts; it does not implement a solver or certify the proposed native integration.

The current SS-128 polynomial is `v*x^2 + u*x - v`, with `v=4868845840118456901` and `u=-12105109008043928083`. Its leading coefficient contains `3^2 * 181`; the remaining factor is `2988855641570569`. The ordinary collector requires both `b` and the quadratic norm to be coprime to `v`. Modulo 3, this permits only the four pairs with both coordinates nonzero among the eight primitive residue pairs. This exclusion alone removes half of primitive residue classes. Discriminant primes 53 and 3797 are also excluded; each has discriminant valuation one.

These exclusions are documented implementation limits, not evidence that the rows are mathematically invalid. Handling them requires actual ideal decomposition. Treating every factor as an ordinary simple root would give incorrect logarithm equations. In particular, primes dividing an order's discriminant require care about the maximal order and conductor. The [CADO-NFS class-group notes](https://github.com/cado-nfs/cado-nfs/blob/master/README.cl) explain this distinction; CADO-NFS is a reference here, not a runtime dependency.

## Setting and conventions

Use the existing family

`g(x)=v*x^2+u*x-v`, `v>0`, `gcd(u,v)=1`, `D=u^2+4*v^2` nonsquare.

For a primitive pair `(a,b)`, `b>0`, the linear element is `beta=a+b*alpha`, where `g(alpha)=0`. Its norm is `G(a,b)/v`, with

`G(a,b)=v*(a^2-b^2)-u*a*b`.

The stored norm is `G`, so a recorded exponent is always `nu=valuation_p(abs(G))`. The ideal contribution can differ from `nu` when a rational scalar has been removed locally. That scalar has zero logarithm in the existing Frobenius anti-projection: rational elements lie in the subfield, and their quadratic Schirokauer vectors have zero linear coefficient.

The intended virtual-log argument retains the existing odd subgroup order, class-number coprimality and certified anti-unit projection. An inert ideal or a Galois-fixed ramified ideal contributes zero in this projection. Split conjugate ideals contribute opposite values. This must also be exercised through native field-log certification before the feature is considered complete.

## Primes dividing the leading coefficient

Set `theta=v*alpha`, so `theta^2+u*theta-v^2=0`. If `p|v`, then `p` does not divide `u` or `D`. The two local ideals correspond to `theta=0` and `theta=-u` modulo `p`, including `p=2`.

Let `e=valuation_p(v)`, `P0` denote the first branch and `P1` its conjugate. The denominator ideal is `J=(v,theta+u)`, and `div(alpha)=Jbar/J`. This is the same denominator identity already used to eliminate `L(J)` through the projected map of `alpha`.

For the positive numerator divisor of `beta`, add:

| Condition | Contribution beyond the existing `-J` denominator |
| --- | --- |
| `p|a`, `p` does not divide `b` | `nu * P0` |
| `p|b`, `p` does not divide `a` | `nu * P1` |
| Neither coordinate divisible by `p` | None |

Primitivity excludes the remaining case. One canonical logarithm suffices: `L(P1)=-L(P0)`. The proposed root tags are zero for `P0` and `p` for the projective branch. They are exceptional tags, not ordinary affine roots.

The oracle independently lifts both roots of the monic polynomial for `theta`, evaluates `a*v+b*theta` on each branch, and subtracts the denominator valuation `e`. This checks the finite and projective cases, including cancellation when a coordinate's valuation equals `e`.

## Odd discriminant primes

Assume `p` is odd, `p` does not divide `v`, and `d=valuation_p(D)>0`. Put `t=floor(d/2)` and `m=D/p^(2*t)`. Locally,

`y=(2*v*alpha+u)/p^t`, `y^2=m`,

`beta=(A+b*p^t*y)/(2*v)`, with `A=2*v*a-u*b`.

If `d` is odd, the remaining quadratic extension is ramified. Its single prime ideal is Galois-fixed, so the anti-log contribution is zero. If `d` is even and `m` is a quadratic nonresidue modulo `p`, the prime is inert and again contributes zero.

For even `d` with `m` a square modulo `p`, choose the smaller root `z` of `y^2=m` modulo `p` as the canonical split branch:

| Norm valuation | Anti-log contribution |
| --- | --- |
| `nu<=2*t` | Zero; this valuation is even and comes from a rational scalar |
| `nu>2*t`, `(A/p^t+b*z) mod p=0` | `+(nu-2*t)` times the canonical split logarithm |
| `nu>2*t`, `(A/p^t-b*z) mod p=0` | `-(nu-2*t)` times that logarithm |

The division by `p^t` must be exact. In the last two cases `b` is a unit modulo `p`; exactly one branch can vanish. For zero-contribution split cases, the proposed tag `p` distinguishes a rational scalar from either actual split branch. The oracle checks these claims with separately lifted roots of `y^2-m`.

## The prime 2

The leading-coefficient case above handles even `v`. Otherwise, an exceptional 2 requires odd `v` and even `u`. Put `m=D/4=(u/2)^2+v^2`.

- If `m mod 8` is 5, the prime is inert; a positive primitive norm valuation is two, and the anti-log contribution is zero.
- If `m` is even, the prime is ramified; a positive primitive norm valuation is one, and its anti-log contribution is zero.
- If `m mod 8` is 1, the extension splits. Use `w=(1+sqrt(m))/2`, satisfying `w^2-w+(1-m)/4=0`, with roots zero and one modulo 2.

In the split case,

`beta=(A'+2*b*w)/v`, `A'=v*a-(u/2+1)*b`.

A positive norm valuation requires odd `a,b`, has `nu>=3`, and contains a common rational factor 2. The canonical branch is the root zero of the polynomial for `w`. The root tag is `(A'/2) mod 2`; the anti-log contribution is `+(nu-2)` for tag zero and `-(nu-2)` for tag one. Lifting the two simple roots of the polynomial for `w` verifies the valuation difference. For this polynomial family, split 2 implies `u` is divisible by 8, which permits a cheap native tag calculation from coordinate residues modulo 4.

## Native integration requirements

The implementation must include all local cases above, rather than relabeling discriminant roots as ordinary ideals. Planned gates are:

- Explicit versioned acceptance metadata. Existing manifests, row hashes and ordinary-only behavior must remain reproducible; older consumers must reject new unsupported semantics.
- Pre-strip supported factor-base exceptions before cofactor-cap selection, and handle exceptional larger primes through the same proved-prime, exponent and bound checks as other cofactors.
- Remove the leading-coefficient coprimality exclusions only for the new mode. Retain primitivity, exact norm products, per-row local branch checks, full maps and cofactor multiplicity limits.
- Represent each nonzero split exceptional anti-log by an explicit quadratic exceptional column. Ramified, inert and rational-scalar contributions remain in the norm witness but add no logarithm column.
- Update equation normalization, singleton filtering, logarithm reconstruction/extension and independent auditors together. Preserve the existing denominator/unit correction and verify the new principal-ideal signs independently.
- Differential tests against p-adic lifts on all supported field widths, malformed branch/exponent rejection, complete source replay, and original-group checks for any recovered answer.
- Matched collection comparisons must report independent retained equations and rank, as well as time. More raw rows alone will not establish a successful precomputation or a state-of-the-art solver.

## Current evidence

Run `python scripts/audit_quadratic_local.py`. It checks 126,150 primitive local cases over seven decomposition branches, with `1<=v<=24`, `-24<=u<=24`, nonsquare `D`, and small primitive coordinate pairs. Both split branches are lifted independently to 20 p-adic levels. This oracle uses ordinary integer arithmetic and checks every invariant even under Python's optimization mode.

These are bounded mathematical checks of the proposed formulas. Native exceptional-factor acceptance, new logarithm columns, large-field integration and end-to-end solver validation remain unimplemented.
