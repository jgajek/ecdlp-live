# Native sieve development

The development executable contains certified Fp2 conjugation polynomial selection, ordinary degree-one factor-base construction, proved-prime cofactorization, a resumable collector with bounded large-prime relations, full Schirokauer vectors, compact unit-map witnesses, unit-corrected equations, certified virtual ideal logs and a bounded individual-log smooth-lift search. These are components for the native NFS/TNFS pipeline. General large-prime descent is still missing. `solve --backend mov` still uses finite-field rho; `pairing_nfs` remains false. These artifacts are not participant proofs and cannot be submitted to ecdlp.live.

All ten SS curves now have native and independently checked polynomial, ordinary factor-base and full Schirokauer-map setup. The squared subgroup modulus needs seven 64-bit limbs on SS-224, ten on SS-320, twelve on SS-384 and sixteen on SS-512. A bounded SS-224 two-sided collection produces rows that pass native journal verification and independent resultant, ideal and map replay. A separate five-limb norm path accepts quadratic coefficients through 256 bits and processes bounded grids on SS-320/384/512. Tests compare its arithmetic and sieve remainders with independent integer resultants and factorization; three 272-cell end-to-end grids passed native and Python journal verification but yielded zero smooth rows. This establishes width handling, not useful relation yield. Certified unit projections, full-rank ideal-log bundles and complete NFS solves remain outstanding on these larger fields. MNT4-126 uses curve rho; this Fp2 pipeline does not implement its degree-four pairing field.

## Fp2 polynomial selection for supersingular curves

For the separate MNT4-126 degree-four reduction, see [the MNT4 guide](mnt4.md). Its Tate images are available as certified components; normal participant recovery still uses curve rho while the TNFS solver remains outstanding.

NFS needs two integer polynomials that define number fields and share an irreducible factor modulo the target prime. The client selects a verified degree-four/degree-two pair for all ten supersingular curves: SS-36/52/68/128/192/224/256/320/384/512. This uses a fixed cyclotomic family of the [conjugation method of Barbulescu, Gaudry, Guillevic and Morain](https://razvanbarbulescu.pages.math.cnrs.fr/p2dd90.pdf). It is not a full polynomial quality search or a comparison with alternative NFS families.

```powershell
./ecdlp.exe sieve select-fp2 --curve ss-128 --out ss128-polynomial.json
./ecdlp.exe sieve verify-fp2 ss128-polynomial.json
python scripts/audit_polynomial.py ss128-polynomial.json
```

The default curve is `ss-128`; the other nine SS curves above are also accepted. SS-192/256 require v0.6.0 or later, and SS-68/224 require v0.7.18 or later. Other curve types are rejected. No handle, daily beacon, GPU or external math program is needed for selection: these polynomials depend on the curve's field and can be reused across daily targets. Selection runs natively inside the executable. Python is an optional independent verifier of all ten curve parameter sets and certificates. The included `fixtures/sieve-fp2-ss128.json` is a fixed example certificate that both verifiers can check.

Write the characteristic as `p`, and choose `c=-1` for `p=3 mod 8`, or `c=1` for `p=7 mod 8`. The selector finds the canonical square root `s` of `2*c` modulo `p`. Exact two-dimensional Gauss reduction finds short integers `(u,v)` satisfying `u=s*v mod p`, with `v>0`. It then constructs:

- `f(X) = X^4 + 1`;
- `g(X) = v*X^2 + u*X + c*v`;
- common factor `psi(X) = X^2 + s*X + c` over `Fp`.

The certificate includes both lattice basis vectors. Verification checks lattice membership, determinant magnitude `p`, Gauss reduction inequalities, coefficient primitivity and a norm bound. It proves `psi` irreducible through its nonsquare discriminant. For `f`, the translated polynomial `f(X+1)` is Eisenstein at two. For primitive `g`, irreducibility of its same-degree reduction proves irreducibility over the rationals. A generic fraction-free Sylvester determinant must equal **exactly `p^2`**. Its canonical decimal string is checked against that exact value, including resultants for the 192/256-bit fields of SS-192/256; polynomial coefficients retain their 256-bit limit. A small coefficient size alone is insufficient. For this SS-128 example, the largest absolute coefficient of `g` has 64 bits; no sieving-time claim follows from that measurement.

The existing Tate reduction represents pairing values as `a+b*i`, with `i^2=-1`. The selected root is `alpha=(-s+s*i)/2`. It satisfies `alpha^2=-c*i` and `psi(alpha)=0`. The explicit isomorphism sends `a+b*i` to `(a+b)+(c*s*b)*X` modulo `psi`. Native tests apply this map to actual SS pairing images and check known powers and subgroup order. Thus the new polynomial representation preserves the finite-field logarithm problem; it does not solve it.

Integer coefficients and lattice entries are canonical signed decimal strings (at most 256 bits); field elements are canonical reduced lowercase hexadecimal strings. The polynomial schema is `ecdlp-participant/sieve-fp2-polynomial/v1`. Certificates are bounded to 64 KiB, reject unknown fields and bind both the characteristic and published subgroup order. Output files are never overwritten. Native verification uses BigInt/BigUint arithmetic and a Bareiss determinant. The optional Python verifier independently checks divisibility by polynomial long division, the resultant using rational Gaussian elimination, irreducibility evidence, lattice conditions and field arithmetic.

The quadratic polynomial is generally **nonmonic**. Relation collection must account for its leading coefficient, denominator/index primes and units; treating it as a monic integral generator would be incorrect. The collector handles the denominator and can opt into maximal-order exceptional valuations for this quadratic family. Tower-field exceptional arithmetic and scalable full-rank collection remain requirements. The client certifies an SS-128 unit-map projection through quadratic-only relations, while SS-128 field-log reconstruction and a complete solve remain unverified. The bounded search below adds root-property ranking within this fixed family; BN/BLS tower-NFS selection, Murphy E and a complete NFS attack remain outstanding.

### Search and rank alternative conjugation pairs

Development builds can compare other primitive vectors in the same reconstruction lattice. This keeps the quartic polynomial, common finite-field factor and pairing embedding, while changing the quadratic number field and its root properties. The default `select-fp2` command continues to produce its original v1 certificate.

```powershell
./ecdlp.exe sieve search-fp2 --curve ss-128 --search-radius 4 --prime-bound 2000 --sample-radius 32768 --samples 1024 --seed 17 --out selected.json --report selection.json
./ecdlp.exe sieve verify-fp2 selected.json
python scripts/audit_polynomial_search.py selection.json selected.json
```

The search enumerates all combinations of the reduced basis with both integer coefficients between `-search-radius` and `search-radius`. It canonicalizes the leading sign, removes duplicates and nonprimitive vectors, and retains quadratic coefficients of at most 256 bits, matching the collector's bound. Search radius is capped at 16. Every candidate passes exact polynomial verification before scoring. The original pair is included, so the selected score cannot be worse than its score within the same run. On SS-256 at radius four, widening this search raises the independently verified candidate count from two to 24. The [selected v3 certificate](../fixtures/sieve-fp2-ss256-selected-v3.json) has a 129-bit coefficient; its exact field setup and native norms have separate verification. Candidate count and score say nothing about relation yield or a complete solve.

Alternatives with coefficients through 128 bits retain `ecdlp-participant/sieve-fp2-polynomial/v2` and method `cyclotomic8-conjugation-lattice-v2`. Wider alternatives use the new `v3` schema and `cyclotomic8-conjugation-lattice-v3` method; old clients reject those certificates. The reduced basis still certifies the reconstruction lattice. The quadratic coefficients separately prove lattice membership, content one, positive leading coefficient, rational irreducibility and the same common factor modulo `p`. A generic Sylvester determinant checks the exact resultant `(k*p)^2`, where `1 <= k <= 65536` and `gcd(k,ell)=1`. Field arithmetic and embedding checks remain mandatory. A heuristic score never substitutes for these proofs.

The score is the mean natural logarithm of `|v*a^2-u*a*b+c*v*b^2|`, plus a bounded projective Murphy-alpha estimate; lower is better. All candidates use the same deterministic SplitMix64 coefficient samples in `-sample-radius..sample-radius` and `1..sample-radius`, rejecting noncoprime pairs. The quartic side is identical across candidates. The alpha calculation includes primes through `prime-bound` (at most 10,000), affine and infinity roots, complete geometric tails for simple roots, and singular-root lifts through prime powers no greater than 65,536. The remaining singular tails and larger primes are omitted. [Murphy's thesis](https://maths-people.anu.edu.au/~brent/pd/Murphy-thesis.pdf) and [Barbulescu and Lachand](https://arxiv.org/html/1403.0184v1#S2) describe the size/root-property model; this implementation uses a bounded heuristic rather than Murphy E or a proof of expected yield.

The report records the parameters, baseline, complete candidate list, individual scores and selected polynomial digest. The independent Python auditor replays enumeration, exact certificates, sampling, projective root contributions and selection. Reports are bounded to 64 MiB; standalone polynomial certificates retain their 64 KiB limit. The runtime budget and Ctrl+C stop scoring before publication. Destinations must be distinct new files. A failure after publishing the completed report can leave that report without the separate selected file; the selected certificate remains inside the report.

A new quadratic polynomial needs its own factor base, unit witness, relations and logarithm precomputation. Existing bundles remain bound to their full polynomial identity and cannot be mixed with these alternatives. Test actual collection yield and useful independent constraints before investing in a new precomputation. A better score alone establishes neither faster collection nor a complete curve solve.

An [independently audited SS-192 pilot](validation/ss192-polynomial-2026-12-22/README.md) compared the default pair with a selected alternative over the same complete 33,558,528-position grid. The selected polynomial retained 13,628 versus 12,468 rows with two large primes per side, but a raw auxiliary-ideal singleton diagnostic left only two versus zero rows in the respective 2-cores. Tightening the selected field's large-prime bound sharply reduced row yield without growing that core. These are polynomial and collection diagnostics, not logarithm rank or signed curve solves; connected special-q relations and certified unit/log precomputation are still needed.

A later [factor-base special-q pilot](validation/ss192-factor-base-q-2026-12-22/README.md) tried 4,096 quadratic q jobs inside that base. Native replay and independent checks accepted 23,596 rows, but after combining both pilots with earlier archives, all 50,648 distinct physical rows still peel from the full quadratic divisor matrix. The 78,036 singleton above-base ideals identify relation connectivity, rather than raw row yield, as the immediate collection bottleneck for this data set.

A [singleton-targeted SS-192 q pilot](validation/ss192-targeted-q-2026-12-22/README.md) selected 64 already observed one-large-prime ideals from that data and completed three independently audited geometries. Radius-512, radius-1,024 and quadratic-root radius-1,024 strips retained 49, 62 and 60 rows respectively, but only three distinct physical rows were new across them. Those rows raise the large-prime-only core from 240 to 246 after pairing their q anchors; the full divisor core remains zero. This is a relation-connectivity diagnostic, not a signed solve or a measured attack speedup.

Three alternating-order SS-128 comparisons use the same frozen executable, physical grid through 8,192, base bound 100,000, two large factors per side through 1,000,000 and eight workers. Every supplied row passes independent auditing, and decoded payloads repeat exactly within each field:

| Polynomial | Accepted rows per run | Median complete collection | Accepted rows/second |
| --- | ---: | ---: | ---: |
| Original reduced pair | 7,840 | 9.185 s | 853.6 |
| Selected alternative | 11,728 | 11.698 s | 1,002.6 |

The selected pair supplies 49.6% more accepted rows and 17.5% more rows per second on this workload. Its larger coefficients use the current 192-bit norm path, which is included in the timing; the baseline uses 128-bit norms. Python audit time is excluded. The quadratic fields and base sizes differ, so these counts do not measure independent constraints against a common base. No new unit/log precomputation, complete solve, external-reference speedup or GPU result follows. [Validation](validation-polynomial-search.json) includes every sample, hashes, arithmetic checks and limits. The published search can be audited without collecting relations:

```powershell
python scripts/audit_polynomial_search.py fixtures/sieve-polynomial-search-ss128.json fixtures/sieve-fp2-ss128-selected.json
```

## Ordinary degree-one factor bases

A factor base names the small prime ideals used to describe smooth algebraic norms. For the selected SS polynomials, the client constructs **all ordinary simple affine roots** up to a chosen rational-prime bound. It separately records primes where the leading coefficient or polynomial discriminant vanishes. That distinction matters: a root after a degree drop does not by itself justify applying the ordinary ideal-valuation rules.

```powershell
./ecdlp.exe sieve build-factor-base --polynomial ss128-polynomial.json --bound 10000 --out ss128-factor-base.json
./ecdlp.exe sieve verify-factor-base ss128-factor-base.json
python scripts/audit_factor_base.py ss128-factor-base.json
```

`--bound` defaults to 10,000 and accepts 2–1,000,000. Both sides use the same inclusive bound. Side zero is `f`, and side one is `g`. Each ordinary record contains a rational prime and the strictly increasing list of its simple affine roots. These correspond to degree-one ideals away from the leading coefficient and discriminant. Primes with no ordinary roots have no ordinary record. Each exceptional record identifies whether the prime divides the leading coefficient, discriminant, or both. This is a list of exceptions **within the bound**, not a complete factorization of those integers.

The native builder uses Eratosthenes for rational primes. For `f=X^4+1`, ordinary roots exist precisely at primes congruent to one modulo eight; a quadratic nonresidue raised to `(prime-1)/8` yields an eighth root and all four roots follow. The quadratic side uses exact discriminants, modular inversion and Tonelli–Shanks square roots. Coefficients and discriminants retain their full signed width before reduction. No floating-point root finding or enumeration of all residues is used in the builder.

Verification rechecks the embedded polynomial certificate and **every rational prime through the bound**. It checks expected root counts, strict ordering, reduction, the polynomial equation, a nonzero derivative and every exceptional-prime classification. Validating only the listed roots would not detect omissions. Excess, composite, duplicated, out-of-bound or mislabeled prime entries are rejected. The independent Python auditor uses trial division for primes and different integer arithmetic; process tests additionally compare against exhaustive root enumeration at small bounds.

The artifact embeds the full polynomial certificate and its canonical SHA-256 identity, so it remains independently verifiable after the source polynomial file is moved. Reordering JSON object keys does not change that identity. Schema `ecdlp-participant/sieve-factor-base/v1` requires coverage `ordinary-simple-affine/v1`, rejects unknown fields, and limits the input to 64 MiB. Output files are never overwritten. `fixtures/sieve-factor-base-ss128-257.json` is an independently audited small example. Structural bounds are not a byte-accurate RAM quota.

This is not a complete NFS factor base: the status reports `complete_nfs_factor_base: false`. Its stored root catalog remains ordinary-only. The collector below adds the quartic prime at two and the quadratic denominator explicitly, and can opt into the supported maximal-order quadratic exceptional arithmetic. Certified unit projections, sufficiently connected full-rank logarithms and complete descent are separate requirements.

## Collecting smooth ideal relations

A relation records how one algebraic element factors into named prime ideals. The collector searches primitive pairs `(a,b)` with `b>0`, uses the same element `a+b*X` in both number fields, and retains a row only when both integer norm forms factor completely over the supported ideals. It also stores exact full Schirokauer vectors for later unit corrections. A row is an ideal-factorization identity, **not yet a discrete-log equation with a certified unit projection**.

New collections can add `--quadratic-exceptions` to handle leading-coefficient, projective, ramified, inert and conductor-prime factors of the supported quadratic family. The same creation option works on `collect-batch`; its version is saved for immutable resume. Full norm powers are retained even when an ideal has zero contribution to the projected log equation. The [arithmetic guide](quadratic-exceptions-design.md) specifies branch tags, denominator corrections, compatibility and verification. Ordinary-only behavior remains the default, and the existing full-divisor unit-class builder still requires ordinary-only sources.

For a small reproducible example:

```powershell
./ecdlp.exe sieve select-fp2 --curve ss-36 --out ss36-polynomial.json
./ecdlp.exe sieve build-factor-base --polynomial ss36-polynomial.json --bound 10000 --out ss36-base.json
./ecdlp.exe sieve collect-relations --factor-base ss36-base.json --directory ss36-relations --radius 32 --b-max 32 --large-primes 0
./ecdlp.exe sieve verify-relations ss36-relations
python scripts/audit_relations.py ss36-relations
```

This example retains 20 verified rows from 2,080 grid positions. SS-52 and SS-128 use the same commands with their own polynomial and factor base. The directory embeds its complete factor base and polynomial, so it can be moved and resumed without the original input files:

```powershell
./ecdlp.exe sieve collect-relations --directory ss36-relations --seconds 300 --rows 10000
```

Creation defaults to `-1024 <= a <= 1024` and `1 <= b <= 1024`. Both radius and `b-max` accept up to 1,000,000; they are immutable after creation. On resume, omit all creation options, including the large-prime settings below. `--rows` limits **additional** accepted rows in this invocation; `--seconds` bounds the search after startup verification, with cooperative checks between cells and during cofactor arithmetic. Setup, replay verification, one sieve block and final durable writes can extend the wall time. Ctrl+C saves the last processed position. The default journal disk budget is 1 GiB; raise `--max-bytes` on resume if necessary. Unflushed work is recomputed after a hard crash.

### Keeping rows with large primes

Normally the collector also tries to factor each remaining cofactor into at most **two large prime factors per side**, counted with multiplicity. A large prime is above the ordinary factor-base bound. This is the same distinction between a sieving bound and a cofactor bound used in [CADO-NFS's parameter descriptions](https://github.com/cado-nfs/cado-nfs/blob/master/parameters/factor/params.c90); this implementation runs its own native arithmetic and does not invoke CADO-NFS.

```powershell
./ecdlp.exe sieve collect-relations --factor-base ss36-base.json --directory ss36-large-relations --radius 32 --b-max 32 --large-primes 2
```

Development builds accept `--large-primes` values 0, 1, 2 or 3; v0.6.0 accepts up to 2. Both default to 2. Zero keeps only fully smooth rows, as in the first example. `--large-prime-bound` defaults to the minimum of the squared factor-base bound, 10^12 and `ell-1`; an explicit value must be above the factor-base bound, no greater than 10^12 and below the subgroup order. The `ell` restriction keeps all accepted norm factors invertible for Schirokauer maps. `--cofactor-work` defaults to 100,000 native arithmetic steps **per candidate side**. These settings are stored in the manifest and cannot change on resume; use a new collection directory to try a different sampling plan.

The development build also supports opt-in `--large-primes 3` for standalone, physical-grid and special-q batches. Every prime power counts with its exponent: `p^2*q` consumes three factors. An above-base special-q consumes its complete valuation from the same allowance. Remaining cofactor caps are therefore `large-prime-bound` raised to the unused allowance. With the bound capped at `10^12`, even the three-factor product stays below `2^120`, within the existing native cofactor engine. Primality, roots, factor products and maps are still checked before accepting a row. The larger cap can increase cofactor work substantially; enough connected equations and full-rank logarithms still have to be demonstrated.

Matched SS-128 special-q samples at base bounds 10,000 and 30,000 increase from 258 two-prime rows to 548 three-prime rows. Every earlier row is preserved exactly, and every added row needs the third factor. A separate fresh-region grid yields 11 versus 17 rows. Combining the samples with earlier work gives rank 1,563 over 5,894 columns for two primes and rank 1,573 over 5,915 columns for three. The observed-support deficit grows from 4,331 to 4,342, but those matrices include different sets of unknowns. A later comparison against the same complete bound-100,000 base finds 966 versus 969 independent base constraints; see the measurement section below. Smaller protected cores are unchanged. The default stays at two pending representative cost comparisons. A separate 79-row check verifies nine cofactors above the earlier 80-bit ceiling, up to 84 bits. [Three-prime validation](validation-triple-large-primes.json) records geometry, controls, audits and limitations. These samples do not establish an end-to-end NFS gain.

An exact remainder above `large_prime_bound^large_primes` is rejected before factorization. The larger residual is attempted first, using the native rho/ECM engine with a shared immutable ECM plan and fresh per-residue proof caches. Every retained factor has a deterministic 64-bit primality check and an exact product check. Wide unresolved pieces are rejected. Work-budget exhaustion rejects that candidate without claiming that it is nonsmooth; a global time limit or cancellation preserves the current position for retry. The cofactor plan and the per-position random seeds are fixed by the saved algorithm version, so resumed work does not silently switch sampling methods.

The saved work limit is a sampling parameter, not a certificate of effort or exhaustive coverage. Recursive prime certification can introduce even auxiliary integers despite an odd sieve remainder; the engine factors those before constructing odd-modulus Montgomery arithmetic. Native regressions exercise wide Mersenne-prime inputs, and a CLI regression pins an SS-128 row that exposed this case.

For every extra prime, verification checks the individual bound, multiplicity, polynomial root, nonzero derivative and leading coefficient/discriminant exclusions. Roots are computed from `a+b*r=0 mod q`. Accepted prime and root fields use 64-bit integers; dense sieve hit records remain 16 bytes because sieved primes still fit in 32 bits. The native verifier caches at most 65,536 proved primes, and the independent Python auditor uses integer modular exponentiation. Both reject composite factors and count `q^2` as two factors. Large primes create additional ideal columns; their appearance does not itself establish enough shared columns or matrix rank to recover logarithms.

Legacy fully smooth manifests remain readable with the same canonical identity. A large-prime manifest adds `large_primes={bound,max_per_side,cofactor_work}` and uses method `primitive-large-prime-phi8-quadratic/v1`; the envelope schema stays `ecdlp-participant/sieve-relations/v1`. The same journal limits and recovery checks apply to both methods.

The collector divides exact norm remainders in blocks of at most 4,096 positions. Starting with the development build after v0.6.0, it selects a 128-bit, three-limb 192-bit, or five-limb 320-bit path once per collection, with no extra command-line option. The wider path admits the SS-192 and SS-256 quadratic coefficients, including signed magnitudes beyond signed 128-bit range. With coefficient magnitudes below `2^128` and transformed `|a|,b <= 10^6`, the absolute quadratic norm is below `2^170`. Small coefficients retain the original `u128` stripping loop. Only rare first-side survivors use arbitrary-precision product-tree queries; grid norms and word-prime division stay in fixed-width values. Accepted residuals must satisfy the saved cofactor policy, including the development three-factor cap of 120 bits, and verification independently recomputes full resultants and products. Legacy manifest identities and seed rules are unchanged. The v0.6.0 downloads retain the earlier collector width limit. [The validation record](validation-wide-norms.json) includes four independently audited SS-192 rows and eight SS-256 rows with 138–145-bit norms. Matched smaller-field samples retained exactly the same 230 SS-36 rows and 144 SS-128 rows; median times differed by -1.6% and +0.8%, respectively, over three alternating repetitions. These short samples show compatibility within the measured variation, not a speedup or state-of-the-art claim. Each ordinary root `(q,r)` visits only the progression `a=-b*r mod q`, dividing all powers at a hit. Linked hit lists retain ideal exponents without allocating a factor vector for every cell or trial-dividing every accepted norm by the whole base. Native verification independently computes generic BigInt Sylvester resultants, checks exact prime-power products and ideal roots, and recomputes full maps using cached fixed-width Montgomery contexts. The Python auditor streams the journal and uses rational Gaussian elimination for resultants and generic integer quotient-ring arithmetic for maps.

The client also offers `--sieve-first quartic` or `--sieve-first quadratic` for selective collection. It sieves that side first, uses exact prime-product queries for sparse survivors on the other side, and retains root sieving for dense blocks. Both norm factorizations are still required and verified. The flag can change between resumes without changing the saved relation identity; it conflicts with `--quadratic-only`. See the [CurveSmash integration notes](curvesmash.md) for the implementation, measurements and outstanding research methods.

### Measuring useful logarithm information

Raw row counts measure collection output. Matrix rank measures independent information. Comparing `columns - rank` also requires care: a new campaign can introduce previously unseen factor-base ideals, changing the set of columns being counted. An increased observed-support deficit alone does not prove that a strategy lost useful information.

Choose one fixed factor base for the comparison, including its unobserved ideals, nonzero exceptional branches and quadratic-unit column. Treat larger-prime columns as auxiliary unknowns. For the complete coefficient matrix `A`, let `A_aux` retain only auxiliary columns. The number of independent constraints on the fixed base is `rank(A) - rank(A_aux)`: auxiliary unknowns must first be eliminated before a row supplies information about that base. Compute both ranks over the subgroup field. This is a collection diagnostic; it does not provide the native rank certificates or recovered logarithms required by the solver.

The SS-128 bound-100,000 base contains 9,539 target columns under the existing Frobenius normalization. Exact independent modular elimination gives:

| Sample | Full matrix rank | Auxiliary-column rank | Independent base constraints | Missing base constraints |
| --- | ---: | ---: | ---: | ---: |
| Earlier two-large-prime control | 1,563 | 597 | 966 | 8,573 |
| Earlier three-large-prime treatment | 1,573 | 604 | 969 | 8,570 |
| Added special-q regions inside the base | 1,589 | 615 | 974 | 8,565 |

The last campaign completes 3,966 jobs over 188,020,852 positions and independently checks all 4,727 supplied rows. All earlier 1,573 retained equations survive, but the gain is only five constraints on the fixed base. Peeling singleton columns across the entire new matrix leaves no rows. These results motivate better polynomial quality, side balance and connected relation yield before scaling this sampling region. The [validation report](validation-internal-q.json) records commands, input hashes, full audits, exact ranks and a 6,920-case small-field projection oracle. Complete SS-128 precomputation remains unfinished.

### Special-q lattice collection (development)

Ordinary collection walks a rectangular box of integer pairs. Special-q collection first chooses an ordinary prime ideal `(q,r)` on one polynomial side. Every enumerated pair then satisfies `a+r*b=0 mod q`, so that ideal already divides its norm. This concentrates work on a selected divisor and explores a different, skewed region of integer pairs.

Choose a prime and one of its roots from `sides[0].ordinary` (quartic) or `sides[1].ordinary` (quadratic) in your factor-base JSON. Supply all three creation flags; the following uses shell variables for your chosen ideal:

```powershell
./ecdlp.exe sieve collect-relations --factor-base base.json --directory lattice-relations --special-q-side quadratic --special-q $q --special-q-root $root --radius 256 --b-max 256 --large-primes 0 --sieve-first quadratic
./ecdlp.exe sieve collect-relations --directory lattice-relations --seconds 60
./ecdlp.exe sieve verify-relations lattice-relations
python scripts/audit_relations.py lattice-relations
```

The native client Gauss-reduces the exact lattice generated by `(q,0),(-r,1)`. In this mode, `--radius` and `--b-max` bound **lattice coordinates** `-radius <= i <= radius`, `1 <= j <= b-max`, rather than the resulting `a,b`. The saved basis maps each cursor position to `i*basis[0]+j*basis[1]`. Negative `b` flips both signs; `b=0` is excluded. The half-plane `j>0` prevents duplicate representatives under this sign normalization. Creation verifies that every transformed `|a|,|b|` is at most one million; reduce the coordinate bounds if necessary.

Ordinary ideal roots are transformed once at setup. A row uses progressions in `i`, vertical conditions on `j`, or the whole slice, including the fixed special-q divisor. Every power is divided exactly. Neither special-q nor any other factor receives an assumed exponent of one. All existing primality, ideal-root, resultant, denominator, map and cofactor checks still apply. Both fully smooth and large-prime plans work, and `--sieve-first` remains a runtime choice.

Special-q can also be **above the active factor-base bound**, up to `--large-prime-bound` (at most 10^12 and below `ell`). This requires `--large-primes 1`, `2` or `3`. You can obtain a candidate root from a larger verified factor-base file while keeping the active base small; the client independently proves the supplied prime and ordinary simple root. For a prime beyond the active base, use the same creation flags with a suitable cofactor plan:

```powershell
./ecdlp.exe sieve collect-relations --factor-base base.json --directory large-q-relations --special-q-side quartic --special-q $q --special-q-root $root --radius 64 --b-max 64 --large-primes 2 --large-prime-bound 1000000000
```

The full power of this larger special-q is removed from each active norm before cofactorization and recorded explicitly. Its exponent consumes the same large-prime slots as any other factor: if `q^2` uses both slots, any remaining large factor rejects the candidate. Over-limit powers are rejected before invoking the cofactor engine. Selective-side survivor bounds account for these consumed slots too. The selected prime receives no exemption from the factor bound, multiplicity limit, final product proof or independent audit. Coefficient bounds still apply, so some large-q/basis/box combinations require smaller coordinate bounds or are unavailable under the current one-million coefficient limit.

The manifest adds `special_q={side,prime,root,basis}` and a distinct `primitive-special-q-smooth-phi8-quadratic/v1` or `primitive-special-q-large-prime-phi8-quadratic/v1` method. Ordinary journals keep their previous byte identity. Resume uses the saved ideal, basis and bounds and rejects creation flags before opening the journal for repair. The independent auditor checks lattice determinant, reduction, congruence, coordinate mapping and every saved mathematical row. Lattice snapshots can supply the existing unit/log-equation builders.

Special-q batches schedule multiple ideals, checked aggregation combines overlapping jobs, and development builds can perform the bounded ordinary-ideal descent described below. Embedding-weighted regions and complete SS-128 NFS performance remain outstanding. Different ideals and coordinate boxes can overlap; row counts from separate jobs cannot be added as independent relations without deduplication.

A real SS-128 check used base bound 100,000 and 33,558,528 coordinate positions per geometry. The quadratic ideal `(7,2)` yielded 20 independently audited rows; quartic `(17,2)` yielded 9. The quadratic sample builds 20 independently audited logarithm equations with 197 columns, still underconstrained. The unchanged rectangular control retained its exact 58-row audit hash. These geometries cover different integer regions and do not establish a speedup; [the validation record](validation-special-q.json) includes timings, bases, hashes and scope.

The later larger-q check kept base bound 100,000 and allowed two large factors per side up to 10^12. On 2,080 coordinate positions each, quartic `(100049,38411)` supplied 21 audited rows and quadratic `(100019,67628)` supplied 25. The quartic sample builds 21 audited equations with 146 columns, still underconstrained. [The larger-q record](validation-large-special-q.json) pins the sampling work limit, exact bases, hashes, timings and separate wide-metadata check. These are functional samples with different smoothness plans from the earlier grids, not a throughput comparison.

### Follow a quadratic-norm root

Development builds after v0.6.0 can sample a strip near a real zero of the quadratic norm instead of centering every row at zero:

```powershell
./ecdlp.exe sieve collect-relations --factor-base base.json --directory root-strip --quadratic-root --radius 64 --b-max 256 --seconds 60
./ecdlp.exe sieve collect-relations --directory root-strip --seconds 60
```

The same creation option works with special-q jobs and `collect-batch`. It can lower quadratic norms while increasing quartic norms, so its value depends on the polynomial, lattice and strip dimensions. The default remains the rectangle. Use retained unique equations and the pruned core to assess progress, rather than raw row counts alone.

The manifest's optional `quadratic_root:true` has fixed version-one semantics. In the active coordinate basis, write the quadratic norm as `A*i^2+B*i*j+C*j^2`. Choose its real root `tau` with smaller absolute value (the plus root of the positive-denominator quadratic formula at a tie), and define `s=floor(2^32*tau)`. For each `j` from one through `b_max`, visit `i=floor(s*j/2^32)+k`, with every `k` in `[-radius,radius]`. Special-q jobs then apply their canonical lattice basis and physical sign normalization as usual. The rational slope is less than one part in `2^32` below the exact root; it defines the strip even at rounding boundaries.

Setup uses exact integer square roots and division. Coordinate mapping uses bounded integer arithmetic, with no floating-point root or arbitrary-precision operation per position. A rational envelope proves both physical coefficients remain within one million for the entire strip, including every intermediate row and rounding discontinuity; conservative bounds can reject a region near that limit. Nonreal or degenerate norms are refused. Saved row indexes refer to the offset `k`, so the immutable manifest reproduces positions during resume, journal verification and portable equation replay. Old rectangular manifests omit the new field and retain their original identities.

`--quadratic-root` and `--frobenius-q` cannot be combined: the existing signed-rotation proof covers rectangular grids, and has not established coverage for these strips. Native generated-q selection, large primes, selective-side sieving, bounded journals, torn-tail recovery and independent Python audits support the new region. Whole-grid SS-36 enumeration and nonempty SS-192/256 process checks supplement per-cell fixed-width tests on all five SS fields. [Validation and matched collection trials](validation-root-strips.json) record the measured limits. Complete full-rank precomputation and NFS remain unfinished.

Two untuned SS-128 trials used the same 96 ideals, factor base 100,000 and four CPU workers. Three alternating-order repetitions produced identical rows within each mode. Times include the complete collection command; caches were warm and CPU affinity was not pinned.

| Offset radius / rows | Mode | Unique equations | Retained core equations / columns | Median seconds |
| --- | --- | ---: | ---: | ---: |
| 16 / 512 | Rectangle | 64 | 1 / 12 | 2.414 |
| 16 / 512 | Root strip | 64 | 2 / 23 | 2.144 |
| 64 / 256 | Rectangle | 150 | 5 / 53 | 1.833 |
| 64 / 256 | Root strip | 148 | 8 / 86 | 1.876 |

Combining both wider regions supplies 203 distinct equations and the same eight-equation core. Every original bundle and selected core passes independent mathematical reconstruction. These small samples show additional coverage and a modest core gain, with mixed timing results; they do not establish a general speedup or sufficient rank.

A later selected-field SS-128 pilot uses local radius one and physical bounds 131,072 and one million. Four completed 64-job profiles supply 120 audited raw rows; the 45 rows from the smaller regions are exact prefixes of the 75 larger-region rows. Combining the larger-region data with previous raw sources raises useful fixed-base constraints from 862 to 864 against the same 9,596-column target, leaving 8,732 missing. Each size retains only one protected equation on its own. Lower sampled quadratic norms have not supplied sufficient connectivity to justify scaling this geometry blindly. [Thin-strip validation](validation-thin-q.json) records the norm samples, inputs, prefix checks and independently replayed cores.

### Exact search acceleration

Development builds choose 128-bit quadratic norms whenever exact checked arithmetic proves `(abs(u)+2*v)*10^12 <= i128::MAX`. The existing grid validation already bounds both physical coordinates by one million. This inequality bounds every signed intermediate of `v*a^2-u*a*b+c*v*b^2`, including cancellation cases. Larger coefficients use the 192-bit path through 128 bits and the five-limb path through 256 bits. A discriminant wider than 128 bits is stored and checked independently; it no longer forces wider per-cell norms. Ordinary-prime exclusions retain exact BigUint gcd checks when the discriminant does not fit.

All 65 mathematical files per run match earlier independently audited references in twelve matched width trials, and old/new binaries resume each other's journals while preserving their existing prefixes. Timing observations are mixed: the selected-field median changes from 12.401 to 12.018 seconds, while the original-field control changes from 9.782 to 9.915 seconds. These three-repeat measurements use uncontrolled caches and affinity; broader performance remains unverified. No manifest, sampling seed, row or checkpoint format changes. [Validation](validation-selected-field.json).

Development builds cache inverses for repeated division by ordinary odd primes. Divisions proceed from the low machine word upward; a zero final carry proves that the quotient is exact. Even divisors keep the reference division path. The same method covers 128-bit and three-word norms, including repeated prime powers. This is the modular-inverse technique described in the [GMP exact-division manual](https://gmplib.org/manual/Exact-Division), implemented here in native Rust without adding a dependency.

Search-only tables are prepared on first use. Verifying an existing journal still checks its manifest, factor base and every relation, but does not construct unused search directions. When preparing special-q directions, one modular inversion supplies all nonzero root directions at each rational prime.

For narrow special-q grids, hits from larger factor-base primes can be scheduled across several rows. An exact reduced lattice enumerates the enclosing integer box; each hit must also lie inside the actual rectangular or shifted strip. Small primes and vertical directions retain direct progression scans. Windows have bounded area and hit capacity. If a window is unsuitable or fills its buffer, the collector discards it before division and scans the original progressions. This changes work scheduling, not the searched positions or acceptance rules. Manifests, resume identities and row formats remain unchanged.

Matched trials on the Intel Core Ultra 7 155H preserved every canonical manifest and decoded row. The table reports complete CLI medians against commit `5ad1cd9`, including setup and durable output:

| SS-128 workload | Repetitions per executable | Collection before / after | Stopped replay before / after |
| --- | ---: | ---: | ---: |
| 256 rectangular jobs, base bound 1,000,000 | 6 | 5.628 / 4.399 s | 18.583 / 10.867 s |
| 96 root-strip jobs, base bound 100,000 | 3 | 1.993 / 1.446 s | 0.956 / 0.665 s |

The larger case includes one unexplained 38.038-second new-build run. Keeping that sample makes its average collection time worse: 10.015 seconds versus 5.626 seconds before. Three additional matched trials did not reproduce the delay; median process CPU time across those trials fell from 40.422 to 30.109 seconds, summed across threads. Caches were not flushed and CPU affinity was not pinned. The much shorter SS-36 and SS-256 cases showed slightly worse new-build medians. These measurements establish neither a general latency improvement nor end-to-end NFS performance. The [validation record](validation-exact-sieve.json) includes every sample, ranges, CPU accounting, exact-copy checks and independent mathematical audits.

### Parallel physical-grid batches

`collect-batch --grid` divides one physical search into disjoint row bands and runs them on local CPU workers. Each band has its own verified manifest and durable journal. The saved plan proves that the bands cover the requested row interval exactly, without overlap or gaps.

```powershell
./ecdlp.exe sieve collect-batch --grid --directory grid-batch --factor-base base.json --radius 8192 --b-max 8192 --jobs 32 --workers 8 --quadratic-exceptions --large-primes 2 --large-prime-bound 1000000 --cofactor-work 20000 --seconds 600 --rows 1000000
./ecdlp.exe sieve batch-status grid-batch
./ecdlp.exe sieve collect-batch --directory grid-batch --workers 8 --seconds 600 --rows 1000000
python scripts/audit_grid_batch.py grid-batch
```

The initial `b` interval is `1..b-max`; creation-only `--b-min` chooses another positive starting row. The radius gives the inclusive `a` interval `-radius..radius`. `--quadratic-root` instead uses the existing exact root-strip shift for each global row. Each bound is at most one million, and the collector checks the complete physical-coordinate envelope before publishing a plan.

`--jobs` is the maximum number of bands. It defaults to one band per requested worker, with at most one band per row. Extra bands let workers take another job when they finish. Worker count, time budget, additional row budget and journal byte budget can change on resume; creation parameters are immutable. `--rows` still applies per child per invocation. Changing worker count resumes the saved bands rather than repartitioning the grid.

Grid batches automatically use norm-derived cofactor seeds when large primes are enabled. The same residual norm receives the same seed independently of its band-relative index. Each child checks its exact saved range and factor base before replay. Standalone `collect-relations` also supports `--b-min`, including lattice/root-strip jobs; its journal index starts at zero for the declared interval.

The grid plan uses schema `ecdlp-participant/sieve-batch/v2`, with an empty ideal list and explicit `row_bands`. Children record `b_min` in their manifests; older readers reject that unsupported field. Existing v1 special-q plans retain their original canonical identity. The independent grid auditor reconstructs the balanced partition through a carried remainder, checks every existing child identity, and audits every supplied row. It checks declared coverage and mathematics, rather than certifying that no candidate was missed or that a matrix has full rank.

Stopped batches can be imported through the same `--batch` arguments used by equation construction and `filter-relations`. Unstarted directories contain no data and are skipped; a journal without its manifest is an error. Coalescing replaces band-relative indexes with generic physical-grid indexes and drops the sampling range after checking the original rows. Unit-associate rows can still normalize to the same equation even when their physical coordinates differ.

The native recovery path retains child journals after time limits, forced process exit or worker errors. Tests cover relocation, exact serial/grid row agreement, range tampering, gaps/overlaps, parent locks, torn-tail recovery and importing a stopped batch with unstarted children.

For a matched local measurement, use the same partition with one worker and several workers:

```powershell
python scripts/benchmark_grid.py --binary ./ecdlp.exe --factor-base base.json --out grid-measurements --radius 4096 --b-max 4096 --jobs 8 --workers 8 --quadratic-exceptions --large-primes 2 --large-prime-bound 1000000 --cofactor-work 20000
```

The script alternates method order, refuses incomplete grids, compares exact decoded rows and runs independent audits after timing. Its measurements include setup, search and durable writes. They measure this client's CPU collection workload, not a complete NFS solve or an external solver comparison.

A matched SS-128 check on the Intel Core Ultra 7 155H uses radius 4,096, rows 1–4,096, eight saved bands, base bound 100,000, two large primes per side bounded by one million, and exceptional-factor arithmetic. Three alternating-order repeats give median complete collection times of **15.360 seconds with one worker** and **3.776 seconds with eight workers**. Every run produces the same 3,810 decoded rows, with independent partition and mathematical replay. Caches and CPU affinity were uncontrolled. [Validation](validation-grid-batches.json) records all samples and the larger campaigns; these figures do not establish complete-precomputation throughput.

### Run and resume a special-q batch

`collect-batch` selects ordinary special-q ideals and runs their collectors on native CPU threads. You choose the worker count and a shared time budget. Start with a short run, inspect its verified progress, and repeat the same command to continue unfinished jobs:

```powershell
./ecdlp.exe sieve collect-batch --directory ss128-batch --factor-base base.json --side quadratic --jobs 32 --radius 64 --b-max 64 --workers 4 --seconds 60
./ecdlp.exe sieve batch-status ss128-batch
./ecdlp.exe sieve collect-batch --directory ss128-batch --workers 4 --seconds 600
./ecdlp.exe sieve build-log-system --batch ss128-batch --unit-maps fixtures/sieve-unit-class-ss128.json --directory combined-system
```

The first command stores the polynomial, active factor base, cofactor plan, coordinate bounds and selected ideals. Resume needs only the batch directory; it refuses creation options instead of silently changing the job. The original factor-base file can be moved or removed after creation. `--workers` defaults to one and accepts up to 64. `--jobs` selects at most 4,096 ordinary ideals (32 by default); all roots in the selected prime interval count separately. Default selection uses the quadratic side, starting at prime 3. There is no claim that this is a tuned special-q interval.

Development builds reuse the batch's checked, immutable factor-base object when constructing child contexts and replaying stopped batch status. A verification token is valid only for that exact object. Every resumed child's complete canonical manifest must first match the expected plan; only then can it use the shared object. Bounds, ordinary/special-q checks, norm products, maps and all journal rows still receive their normal validation. Restart recreates the token by verifying the saved base again. A fresh standalone collection also reuses its validated context through publication and execution. No option or persisted format changes are required.

Three alternating-order before/after trials on the local Intel Core Ultra 7 155H produced identical canonical manifests and decoded rows, independently audited across all replicas:

| SS-128 workload | Collection before / after | Stopped replay before / after |
| --- | ---: | ---: |
| 96 rectangular jobs, base bound 100,000 | 1.853 / 1.496 s | 1.138 / 0.786 s |
| 96 root-strip jobs, base bound 100,000 | 1.851 / 1.543 s | 1.158 / 0.800 s |
| 32 small jobs, base bound 1,000,000 | 1.784 / 0.833 s | 3.331 / 2.270 s |

These are complete CLI medians, including validation and durable output. Caches were not flushed, affinity was not pinned, and the first sample is included. They measure a local setup/replay improvement, not an end-to-end NFS or external-solver speedup. [Validation and larger-campaign evidence](validation-batch-base-sharing.json) include the parameters and hashes. Child manifests still store full bases; shared on-disk storage and faster batch-to-equation loading remain outstanding.

Two subsequent 4,096-ideal SS-128 trials used q above base 100,000, radius 2,048 and eight lattice rows. With large primes bounded by `10^12`, all jobs reached a six-relation budget, producing 24,576 raw rows and 24,566 distinct equations with 66,550 columns. Bound `10^6` instead completed all grids and produced 1,046 rows, 1,003 equations and 5,823 columns. Both singleton-free cores are empty, confirmed by independent repeated degree scans. The trials scan different prefixes because their row budgets stop at different points; they are connectivity diagnostics, not a matched throughput comparison. More raw rows and cheaper setup have not supplied full-rank logs. Combining and filtering larger campaigns, tuning norm-aware regions and improving descent remain necessary.

For ideals above the active base, supply a larger verified root catalog for the same polynomial:

```powershell
./ecdlp.exe sieve build-factor-base --polynomial polynomial.json --bound 200000 --out q-roots.json
./ecdlp.exe sieve collect-batch --directory large-q-batch --factor-base base.json --q-factor-base q-roots.json --q-min 100001 --q-max 200000 --side quadratic --jobs 32 --radius 64 --b-max 64 --large-primes 2 --large-prime-bound 1000000000000 --cofactor-work 20000 --workers 4 --seconds 600
```

Here the active `base.json` has bound 100,000. The larger catalog supplies only validated prime/root choices; its extra primes do not become ordinary active-base factors. Above-base q consumes the existing large-prime allowance with its full multiplicity. Selection is limited to the verified catalog, whose maximum bound is one million. Geometry, polynomial identity and all ordinary-ideal checks are applied before publishing the batch plan. Reduce coordinate bounds if a chosen lattice would exceed the collector's transformed-coordinate limit.

For a larger interval, `--generate-q` finds primes and ordinary roots natively without building a catalog:

```powershell
./ecdlp.exe sieve collect-batch --directory generated-q-batch --factor-base base.json --generate-q --q-min 34000000 --q-max 34001000 --side quadratic --jobs 8 --radius 32 --b-max 32 --large-primes 2 --large-prime-bound 1000000000000 --cofactor-work 20000 --workers 4 --seconds 60
python scripts/audit_q_selection.py generated-q-batch --q-min 34000000 --q-max 34001000 --jobs 8
./ecdlp.exe sieve collect-batch --directory generated-q-batch --workers 4 --seconds 600
```

Generated selection requires an explicit inclusive interval of at most one million integers, with endpoints in `3..10^12`. The whole interval must fit the active-base or large-prime allowance. It conflicts with `--q-factor-base`. Selection walks primes in increasing order and sorts each ordinary root set; `--jobs` bounds ideals, so its last prime's root list can be truncated. There are no ordinary ideals for exceptional leading-coefficient/discriminant primes. A bounded 4,096-candidate nonresidue search returns an error on exhaustion; it never silently reports an incomplete root set.

The native implementation uses deterministic 64-bit primality witnesses, 128-bit products, Tonelli-Shanks quadratic roots and primitive eighth roots for the quartic. Tests compare catalogs/exhaustive small fields, independent BigUint primality and root counts across all ten SS polynomials, primes near `10^12`, and two-adic square-root orders through 36. The separate Python selection auditor uses integer arithmetic; its quartic method takes successive square roots rather than the native primitive-root formula. It verifies the requested ordered prefix, ordinary roots, the saved factor base and lattice geometry. It does not certify sampling effort or rank.

Selected ideals retain the original v1 batch format and all existing journal checks unless `--adaptive-q` or `--physical-bound` is enabled. Requested interval/options are creation inputs; the saved ideal list determines resume. The selection auditor therefore takes the original interval and ideal cap explicitly. Larger q remains subject to the collector's one-million transformed-coordinate limit. Generation enables experiments outside the catalog; it does not establish that larger q or the example above produces more useful equations. See [generated-q validation](validation-generated-q.json) for accepted rows and connected-equation analysis.

### Target ordinary ideals without certified logs

When a certified field-log bundle covers only part of the active factor base, `collect-batch --missing-logs DIRECTORY` skips special-q ideals whose Frobenius-orbit logarithms are already in that bundle. It applies the filter before the job cap, for both catalog roots and `--generate-q`. The client fully replays the log bundle and requires the exact same polynomial as the batch factor base before publishing a plan. That replay counts against the invocation's `--seconds` budget; choose a budget that covers replay plus collection.

```powershell
./ecdlp.exe sieve collect-batch --directory missing-q --factor-base base.json --missing-logs certified-field-logs --side quartic --q-min 60000 --q-max 100000 --frobenius-q --jobs 64 --share-base --radius 64 --b-max 512 --workers 4 --seconds 3600
./ecdlp.exe sieve batch-status missing-q
./ecdlp.exe sieve collect-batch --directory missing-q --workers 4 --seconds 3600
```

Resume uses the saved, verified ideal list and omits `--missing-logs` and all other creation options; the original log directory is no longer needed for the batch. A missing or altered log bundle, polynomial mismatch or interval with no eligible ideals is rejected. Selecting an unknown ideal makes its logarithm appear in collected equations, but does not by itself resolve that logarithm or establish a complete field-log database. Judge progress by independently checked new constraints and recovered ideal logs, followed by an original-curve proof.

To check a stopped batch independently, pass the same interval, job cap and log bundle to `python scripts/audit_q_selection.py missing-q --q-min 60000 --q-max 100000 --jobs 64 --frobenius-q --missing-logs certified-field-logs`. The auditor binds the log columns to the saved field-log record, reconstructs canonical Frobenius orbits and checks that the selected ideals are the first eligible roots. Its selection check does not replay the full field-log certificate; native batch creation does that verification, while resume checks the saved plan and journals without the bundle.

For a target-driven campaign, the recursive descent workspace's `nodes.json` lists ordinary ideals encountered while splitting that target. Feed it directly to a new batch:

```powershell
./ecdlp.exe sieve collect-batch --directory target-q --factor-base base.json --q-ideals target-descent/nodes.json --missing-logs certified-field-logs --jobs 64 --share-base --radius 16 --b-max 64 --physical-bound 1000000 --workers 8 --seconds 3600
python scripts/audit_q_selection.py target-q --q-ideals target-descent/nodes.json --missing-logs certified-field-logs --jobs 64
```

If the workspace already has `extension.json`, add `--missing-log-extension target-descent/extension.json` to both commands. Native creation replays that certificate and skips its additional resolved ideals too. The independent selection auditor checks the extension's base binding and selected-column order; it does not replay the extension's mathematical proof.

The list is a scheduling hint, not a mathematical certificate: the batch independently verifies each selected prime, ordinary polynomial root, canonical lattice, cofactor allowance and physical coordinate bound. It preserves input order, skips already logged ideals and unfit grids before applying `--jobs`, and saves the selected ideals for portable resume. The input is bounded to 4,096 distinct ideals and 1 MiB. `--q-ideals` also accepts a custom JSON object with schema `ecdlp-participant/sieve-q-ideals/v1` and an `ideals` array of `{ "side": 0, "prime": 68993, "root": 13837 }` objects; this example root belongs to the SS-36 fixture polynomial, so use roots from your active polynomial. The option replaces interval, root-catalog and Frobenius-suppression selection. Target-driven q collection can expose useful equations, but a new logarithm still requires an independently checked implication or full-rank component.

To try closing an existing relation graph, `scripts/plan_frontier_q.py` ranks still-unknown ideal columns already present in a built log system. It first favors ideals appearing in more equations, then equations with fewer remaining unknowns, then smaller prime norms. It checks the saved system and field-log context hashes, binds an optional extension to the field-log record, and can exclude q jobs already collected. Use its output as another `--q-ideals` list:

```powershell
python scripts/plan_frontier_q.py --system-dir combined-system --logs-dir certified-field-logs --extension extension.json --exclude-batch earlier-batch --q-max 1000000 --jobs 256 --out frontier-q.json
./ecdlp.exe sieve collect-batch --directory frontier-batch --factor-base base.json --q-ideals frontier-q.json --missing-logs certified-field-logs --missing-log-extension extension.json --jobs 256 --share-base --radius 16 --b-max 64 --physical-bound 1000000 --large-primes 2 --large-prime-bound 1000000000000 --workers 22 --seconds 3600
python scripts/audit_q_selection.py frontier-batch --q-ideals frontier-q.json --missing-logs certified-field-logs --missing-log-extension extension.json --jobs 256
```

The planner does not prove its inputs or predict log yield. Use previously verified system and certificate artifacts; the native batch creation still replays the field-log proof and validates the selected ideals and every accepted relation. Compare independently checked new ideal logs and eventual original-curve solves, not the planner score, to decide whether this scheduling policy helps.

### Share the factor base on disk

In development builds, add `--share-base` when creating a batch to replace the repeated inline bases in its child manifests with one shared base file. This is useful for hundreds or thousands of small q jobs, where metadata can occupy much more space than the relations themselves. It works with ordinary q jobs, generated q, physical-grid bands, adaptive root strips and physical-bound fitting.

```powershell
./ecdlp.exe sieve collect-batch --directory shared-batch --factor-base base.json --share-base --side quadratic --jobs 64 --radius 64 --b-max 64 --workers 4 --seconds 60
./ecdlp.exe sieve batch-status shared-batch
./ecdlp.exe sieve collect-batch --directory shared-batch --workers 4 --seconds 600
python scripts/audit_relations.py shared-batch/jobs/000000
```

Resume omits creation options, including `--share-base`. Keep or copy the **whole batch directory**: the child references depend on its `bases` directory and `storage.json` policy. A child folder alone is not self-contained in this mode. `build-log-system` and `filter-relations` expand the references into their normal portable mathematical sources, which can be checked independently of the original batch. The parent plan still embeds its own base; the shared pool replaces the copies in the children.

The saved parent marks this storage choice so older clients reject it before starting work. New clients continue to read ordinary inline batches. Shared child files have an explicit version, canonical base digest and fixed batch-relative location. Loading checks the reference and full base value against the batch. During batch collection and status replay, cached pool reuse also checks that the file bytes have not changed. Missing or altered bases, policies and child references are errors. An interrupted initial pool publication can be retried with the original creation command while no parent or child work has been published. Existing journals are never replaced to recover setup.

After expansion, the mathematical manifest, coordinates, cofactor seeds, relation format and journal identity are unchanged. The storage option makes no full-rank or complete-NFS claim.

Four matched SS-128 workloads each contain 64 jobs, covering ordinary q, physical-grid, adaptive-root and physical-bound modes. Total batch storage falls from 67.7–68.2 MB to 2.2–2.8 MB, a 96–97% reduction on these small relation sets. All 256 expanded manifests and all 256 journal files match the previous frozen executable; the three filtered mathematical artifacts are also byte-identical. Both legacy inline resume directions preserve the existing prefix and reproduce the serial rows. Three alternating stopped-replay samples per variant give these median seconds:

| Workload | Inline base | Shared base |
| --- | ---: | ---: |
| Ordinary q | 0.494 | 0.369 |
| Physical-grid bands | 0.619 | 0.532 |
| Adaptive root strips | 0.406 | 0.295 |
| Physical-bound q | 0.617 | 0.523 |

These observations come from one machine with uncontrolled caches and affinity. Local checks pass 211 native tests, 120 CLI tests, six release-helper tests and CPU/CUDA-feature static checks. Pool/reference/policy corruption, changed live cached bases, interrupted setup, forced exit, torn append recovery, relocation and self-contained export are exercised. [Shared-storage validation](validation-shared-disk.json) records the exact bytes, hashes, samples and limits.

Existing inline batches also retain a direct typed reader. Seven alternating pairs after a warmup, pinned to logical CPU zero, give median wall times of 0.400 seconds before and 0.409 seconds after; median Windows process CPU time is 0.391 seconds for both. These short measurements do not establish a universal speed difference.

The comparison also collects additional q regions. Combining all retained raw campaigns yields 1,166 equations over 4,701 observed columns; eliminating auxiliary columns leaves 865 independent constraints on the same 9,596-column target, with 8,731 missing. Every earlier retained equation survives. The storage representation preserves the mathematics; these additional constraints come from the added relation data. Full-rank field logs and complete NFS remain unfinished.

### Fitting special-q root strips

With `--quadratic-root --adaptive-q`, `--b-max` becomes a ceiling for each selected ideal. The scheduler finds the largest end admitted by the existing conservative coordinate proof, keeping the requested radius and first row. It skips an ideal if even the first requested row cannot fit, then continues selecting until the job cap or interval ends. Both catalog and generated selection apply this check **before** counting a job. Without this option, an oversized selected strip still fails preflight.

```powershell
./ecdlp.exe sieve collect-batch --directory adaptive-batch --factor-base base.json --generate-q --q-min 9901 --q-max 10000 --side quadratic --jobs 32 --quadratic-root --adaptive-q --quadratic-exceptions --radius 255 --b-max 512 --large-primes 0 --workers 4 --seconds 600
./ecdlp.exe sieve batch-status adaptive-batch
python scripts/audit_q_selection.py adaptive-batch --q-min 9901 --q-max 10000 --jobs 32
```

The saved v3 parent records one `q_b_max` per ideal. Loading it recomputes every canonical end and rejects changed geometry, modes or end counts. Child manifests and journal formats are unchanged; their exact per-ideal end remains part of their identity. Resume uses the saved plan, so omit creation options. Large-prime adaptive plans automatically use norm-based cofactor seeds. This mode conflicts with physical-grid batching and Frobenius job suppression.

The Python selection audit independently inverts the rational coordinate inequalities, whereas native selection uses monotone binary search. Audit each stopped child with `scripts/audit_relations.py` to check supplied row mathematics as well. Fitting to a coordinate envelope does not select the best relation region, predict yield, prove complete search or establish full matrix rank. [Adaptive-q validation](validation-adaptive-q.json) records the tested scope and retained-equation results.

Two complete 512-job SS-128 campaigns near q=100,000 supply 4,531 independently audited rows. Combining them with earlier work retains rank 1,538 over 5,850 columns. Every earlier retained equation is preserved, but 4,312 variables remain free, 100 more than before. Smaller protected-bound cores also remain underconstrained. The result validates fitting and recovery; this q range does not improve readiness for a full-rank solve. Recorded collection times are observations during other validation work, without a matched-workload speed comparison.

### Keep special-q samples inside a physical box

A small special-q lattice rectangle can still represent very large physical coefficients. In development builds, `--physical-bound H` limits both `|a|` and `b` to `H`, where `H` is between one and one million. It keeps the requested local radius and first row, and shortens each job's last row as needed. An ideal whose first row cannot fit is skipped before it counts toward `--jobs`. Both catalog and generated q selection follow this rule.

```powershell
./ecdlp.exe sieve collect-batch --directory bounded-q --factor-base base.json --generate-q --q-min 10007 --q-max 20000 --side quadratic --jobs 32 --radius 64 --b-max 512 --physical-bound 65536 --frobenius-q --quadratic-exceptions --large-primes 2 --large-prime-bound 1000000 --cofactor-work 20000 --workers 4 --seconds 600 --rows 1000000
python scripts/audit_q_selection.py bounded-q --q-min 10007 --q-max 20000 --jobs 32 --frobenius-q
./ecdlp.exe sieve batch-status bounded-q
./ecdlp.exe sieve collect-batch --directory bounded-q --workers 4 --seconds 600 --rows 1000000
```

The default rectangular mode uses exact endpoint inequalities. Adding `--quadratic-root` instead fits the existing conservative rational strip envelope. Rectangles can also use `--frobenius-q`: signed axis rotation preserves a square physical box, and each suppressed conjugate has the same fitted end. Root strips still cannot use Frobenius suppression. The physical-bound option conflicts with `--grid` and `--adaptive-q`; it supplies the fitting policy itself.

For a rectangular basis `x,y`, the largest absolute value on physical axis `k` is exactly `|x[k]| * radius + |y[k]| * last_row`. The symmetric local column interval can attain that endpoint. Intersecting the two integer inequalities therefore gives the maximal rectangular row end. For root strips the fitted end is maximal under the conservative envelope, which can be smaller than the end obtained by enumerating actual points.

A v4 parent saves `physical_bound` and the canonical `q_b_max` for every selected ideal. Loading it recomputes each end; a changed end, missing bound or mismatched child is rejected. Changing the bound can be mathematically equivalent if it leaves every canonical end unchanged. Large-prime jobs automatically use norm-based cofactor seeds. Child manifests and journals retain their existing formats, and resume requires only the saved directory. Earlier clients cannot load a v4 parent. Earlier v1/v2/v3 plans retain their original serialization and identities.

This is a coordinate control, not a norm-quality optimizer or an optimal polynomial/sampling strategy. A tighter box can remove useful relations. Compare independent constraints on the same fixed base after eliminating auxiliary columns; raw rows, observed columns and total matrix rank alone can overstate progress. The selection auditor verifies geometry and the original ordered prefix; audit stopped child journals separately to verify their relations.

Eight bounded selected-field SS-128 collections finish 256 jobs over 9,227,886 positions, supplying 1,266 independently audited rows. Each bound uses four 32-job profiles on both sides near q=10,000 and q=60,000, with local radius 64 and row ceiling 512. The previous combined data supplies 850 independent constraints against the same 9,596-column target base:

| Physical bound | Audited new rows | Constraints after combining raw sources | Remaining deficit |
| --- | ---: | ---: | ---: |
| 32,768 | 545 | 850 | 8,746 |
| 131,072 | 721 | 862 | 8,734 |

The larger region adds twelve useful constraints and preserves every earlier retained equation. The smaller region adds none. Four comparisons against the previous frozen executable cover both sides and both shapes: at bound one million, all 64 compared child manifest/journal files are byte-identical. Local validation passes 209 native tests, 115 CLI tests and six release-helper tests, plus CPU/CUDA-feature static checks. The result validates fitting and provides a modest connectivity gain; it leaves the logarithm system far from full rank. Repeated inline child bases still dominate disk storage. [Physical-q validation](validation-physical-q.json) records inputs, hashes, rank definitions and the exact limits.

Seven bounded SS-128 checks covered q intervals near 100,000 and 34 million, large-prime counts one/two, bounds from one million to `10^12`, and coordinate radii through 1,536. Every planned grid finished. The native and independent selection checks pass; each exported equation bundle also passes independent replay. The catalog-compatible case preserves the exact earlier plan and all 589 decoded rows. The wider interval supplies 52 accepted rows; the other tighter-plan/larger-region cases supply zero to 56 rows. All exported systems still disappear under recursive large-prime singleton removal. These checks validate candidate generation and report its present limits; they establish no new full-rank logarithm basis or complete-solve speedup, and the default catalog mode is retained.

`--seconds` is shared across workers and includes child setup/replay after plan validation. No new jobs start after the deadline or a stop signal. Active jobs checkpoint their own journals. `--rows` caps additional accepted rows **per child per invocation**; `--max-bytes` caps each child's total journal size (64 MiB by default). Unfinished children continue on the next invocation. A worker error stops new work, checkpoints other active jobs, returns failure and preserves valid data. One OS lock protects the batch; each child also holds the ordinary collector lock. Batch plan and initial child manifests are published atomically, and interrupted journal tails use the collector's existing recovery rules. Complete corruption and changed child manifests remain errors.

Each child is stored under `jobs/000000`, `jobs/000001`, and so on. These remain ordinary portable relation journals, auditable with `verify-relations` and `scripts/audit_relations.py`. `batch-status` on a stopped batch replays all child journals and reports `journals_verified:true`. During a live run it shows the plan-bound advisory cache with that flag false; cached values describe jobs observed in the current invocation. A cache never causes a job to be skipped or accepted as complete. The original journals determine resume and exported equations.

`build-log-system --batch` requires the scheduler to be stopped, checks all saved children against the batch plan, and includes nonempty journals. Mathematical equation verification repeats on export. Default export supports 64 nonempty sources; `--compact-sources` supports 4,096. Both retain the bounds of 200,000 rows, four million supplied terms and 256 MiB per logarithm artifact. A larger collection campaign can exceed these export limits; the command returns an error without silently dropping sources. Shared child-journal storage, NFS work across hosts, tuned scheduling, full-rank SS-128 logs and complete NFS/TNFS remain outstanding. Finishing every selected grid does not establish full rank or a solved challenge.

For a matched local comparison, `scripts/benchmark_batch.py` runs the same ideals and complete grids through sequential CLI collection, one native batch worker, and the requested worker count. It alternates method order, compares every decoded row, and independently audits a representative of each ideal after timing. Startup, setup, collection and durable writes are included. Supply fresh output directories:

```powershell
python scripts/benchmark_batch.py --binary ./ecdlp.exe --factor-base base.json --q-factor-base q-roots.json --directory batch-measurements --jobs 8 --workers 4 --repeats 3
```

The default interval is 100,001 through 200,000 on the quadratic side, with coordinate bounds 64 by 64 and cofactor work 20,000. [Batch validation](validation-special-q-batch.json) records the measured workload and its limits. This compares local implementations, not complete NFS solves or external solvers.

On the local Intel Core Ultra 7 155H (Windows x64), eight SS-128 ideals covered 66,048 coordinate positions and supplied 589 identical checked rows. Three fresh runs per method, in alternating order with warmed file/loader caches, gave these medians:

| Complete collection workload | Median wall time |
| --- | ---: |
| Eight sequential CLI jobs | 0.822 s |
| One native batch worker | 0.772 s |
| Four native batch workers | 0.308 s |

Four workers reduced median wall time by 62.5% on this workload, including process setup, plan validation and durable writes. CPU affinity was not pinned; other OS activity was uncontrolled. Independent audits run after timing, and every decoded row is compared across all outputs. An initial unbuffered atomic JSON writer made one batch worker take 8.22 seconds. Bounded buffering removed that penalty while retaining explicit flush, file sync and rename ordering; injected serialization failures and the daily/cluster crash tests check publication recovery.

The eight-job export builds 302 distinct equations with 1,609 columns, removing 287 duplicates. Native and independent replay pass. Recursively removing rows with singleton large-prime ideals removes **all 302 equations** in this small sample, so the collection does not yet constrain a full factor-base logarithm system. Tuning ideal ranges/cofactor policies and collecting enough connected relations remain necessary; this measured collection speedup is not a complete NFS speedup.

To avoid collecting equivalent q grids, add creation-only `--frobenius-q`. It works with catalog roots and `--generate-q`:

```powershell
./ecdlp.exe sieve collect-batch --directory orbit-batch --factor-base base.json --generate-q --frobenius-q --q-min 1000 --q-max 1483 --side quadratic --jobs 4096 --radius 256 --b-max 256 --large-primes 2 --large-prime-bound 1000000 --cofactor-work 20000 --workers 4 --seconds 120
python scripts/audit_q_selection.py orbit-batch --q-min 1000 --q-max 1483 --jobs 4096 --frobenius-q
```

The verified Phi8/negative-constant quadratic family has `alpha^p=alpha^3=-1/alpha`. Multiplying the conjugate of `a+b*alpha` by alpha gives `-b+a*alpha`. The rotation `(a,b) -> (-b,a)` preserves the quartic norm and negates the quadratic norm; primitive-pair and ordinary-denominator acceptance conditions remain equivalent. On both sides it sends root `r` to `-1/r mod q` (also `r^3` on Phi8). The unit-corrected logarithm equation changes by an overall sign, removed by equation normalization.

Root equivalence alone is insufficient: two reduced bases can choose different long vectors at rounding ties. The selector keeps the smaller root and omits its partner only if the partner's exact reduced basis is the rotated representative basis up to independent vector signs. This proves coverage of the entire symmetric-i, positive-j box after physical sign folding, including unequal coordinate bounds. Both jobs remain when that proof fails. The ideal cap counts retained jobs; capped prefixes therefore need not cover the same prime interval as default selection. The Python auditor independently reconstructs the exact basis/selection and checks the declared interval and cap.

Large-prime jobs selected this way automatically record `cofactor_seed:"norm-v1"` in their manifests. It seeds bounded factor attempts from the side and residual norm, so mirrored grid positions use identical attempts. Grid-index seeds can otherwise reject different positions when the cofactor budget expires; skipping a conjugate job would then remove a second, differently seeded attempt. Creation-only `--norm-cofactor-seeds` enables the same rule without suppressing jobs, for matched comparisons. It requires a large-prime plan. Old journals omit this field and retain their original index seeds and hashes; resume uses the saved rule. Unknown seed versions are refused. Complete grids with the same norm-seed rule are required for equation-preserving comparisons; a time-limited partial run need not contain the same rows.

`scripts/benchmark_q_orbits.py` runs three fresh, alternating-order comparisons by default. Both modes use norm seeds when large primes are enabled. It refuses unfinished grids or an interval that reaches the ideal cap, checks byte-identical mathematical systems, and runs independent selection/equation audits after timing:

```powershell
python scripts/benchmark_q_orbits.py --binary ./ecdlp.exe --factor-base base.json --unit-maps fixtures/sieve-unit-class-ss128.json --q-min 1000 --q-max 1483 --out orbit-measurements
```

This avoids duplicate mathematical work; it does not increase matrix rank or establish complete NFS performance. [Validation](validation-q-orbits.json) records measured collection costs and the scope of the exact comparisons.

On the local Intel Core Ultra 7 155H, three alternating-order full-interval comparisons used the same release binary, four workers, quadratic q from 1,000 through 1,483 and coordinate bounds 256 by 256. Exports were byte-identical across all repeats and modes, and both representative bundles passed independent selection and equation replay:

| Collection sample | All roots: jobs / median | Proved orbit grids: jobs / median | Lower wall time |
| --- | ---: | ---: | ---: |
| SS-128, base 100,000, two large primes bounded by one million | 64 / 2.536 s | 32 / 1.210 s | 52.3% |
| SS-36, base 10,000, fully smooth | 66 / 0.861 s | 33 / 0.479 s | 44.4% |

The SS-128 modes retained 596 and 298 raw rows respectively, with the same 279 distinct equations and 1,780 columns. Recursive large-prime singleton removal leaves ten equations. SS-36 retained 212 and 106 rows, with the same 95 equations and 389 columns. These samples demonstrate less duplicated collection effort, while both matrices remain underconstrained. The recorded timings include setup and durable writes and exclude the subsequent exports/audits; warm caches, unpinned CPU affinity and other OS activity limit generalization.

A broader SS-128 interval from 1,000 through 6,000 finished all 322 selected jobs and supplied 2,390 rows. The compact export has 1,724 distinct equations and 7,996 columns; exact logical-column comparison preserves every one of the smaller sample's 279 equations. Native and independent audits pass. Large-prime singleton removal leaves 48 equations, so connected-data growth is observable, but full rank is still absent. This single broader run is dataset evidence, not a comparative timing.

The nonmonic correction is explicit. With `theta=v*alpha`, the integral quadratic polynomial is `theta^2+u*theta+c*v^2`, its discriminant is `D=u^2-4*c*v^2`, and `J=(v,theta+u)` has norm `v`. Acceptance requires `gcd(a,b)=gcd(b,v)=gcd(Fg,v*D)=1`, where `Fg=v*a^2-u*a*b+c*v*b^2`. The quadratic ideal identity is

```text
(a+b*alpha) = product ordinary_ideals^exponent * J^(-1)
Norm(a+b*alpha) = Fg/v
```

The verifier proves `gcd(u,v)=gcd(v,D)=1`, checks the stored integral polynomial and `J`, and requires denominator exponent `-1` in every row. At each prime dividing `v`, the finite branch of `theta` has numerator valuation `ord_q(v)` while the pole branch has valuation zero; division by `v` leaves precisely the inverse `J`. Ordinary primes avoid the polynomial discriminant and leading coefficient, so the simple-root ideal rules apply; see [Dedekind's index theorem](https://kconrad.math.uconn.edu/blurbs/gradnumthy/dedekind-index-thm.pdf). Independent Hensel-lift tests check the actual local valuations on the small curve.

On the quartic side, `pi=1-zeta_8` has norm two. `Phi8(1-T)=T^4-4*T^3+6*T^2-4*T+2` is Eisenstein at two, giving the unique totally ramified prime `(pi)` with `(2)=(pi)^4`. For primitive `(a,b)`, the exponent of this prime in `(a+b*zeta_8)` is one when both are odd and zero otherwise, as checked by `a^4+b^4 mod 4`. It is stored separately from ordinary roots. Omitting all even quartic norms would incorrectly discard useful rows, and can discard every admissible row when `v` is even.

`manifest.json` uses schema `ecdlp-participant/sieve-relations/v1` and binds the grid, embedded factor base and denominator descriptor. `relations.bin` is streamed: its 40-byte header is `ECDREL01` plus the canonical manifest SHA-256; each frame contains a little-endian 32-bit payload length, a JSON cursor interval with at most 128 rows, and SHA-256 over the manifest identity, length and payload. Frames are limited to 8 MiB. A frame is flushed to disk before its cursor is acknowledged in memory. Exclusive directory and journal locks prevent concurrent writers. Resume rechecks all rows and can truncate an incomplete final write, but complete checksum or mathematical corruption fails closed. These hashes detect corruption; they do not authenticate an untrusted producer. `verify-relations` never repairs the journal. The optional Python auditor must be run while collection is stopped.

One Windows x64 capacity check on the local Intel Core Ultra 7 155H used bound 100,000, radius 128 and `b-max=128` (32,896 positions per curve), with fully smooth rows only. It retained 438 SS-36 rows in 100 ms, 300 SS-52 rows in 89 ms and two SS-128 rows in 60 ms. Those are single process-wall measurements including startup, embedded-base verification, exact maps, per-row checks and durable output, with factor-base construction measured separately. Independent Python audits checked every retained row. The small sample, different norm sizes and absence of a reference implementation prevent treating these as comparative NFS performance results. The process suite pins these row counts and independently checks the wide-curve maps.

A follow-up serial comparison against that native client used the same grid and base, with the new default large-prime bound 10^10 and work limit 100,000. Every saved row was independently audited. Fully smooth results exactly matched the earlier client's positions. Rounded process-wall results for the new client were:

| Curve | Fully smooth rows / time | One large factor per side: rows / time | Two large factors per side: rows / time | Rows after removing large-prime singletons |
| --- | --- | --- | --- | --- |
| SS-36 | 438 / 98 ms | 4,618 / 727 ms | 4,618 / 718 ms | 438 |
| SS-52 | 300 / 88 ms | 4,368 / 786 ms | 4,784 / 943 ms | 300 |
| SS-128 | 2 / 60 ms | 272 / 257 ms | 1,107 / 1,292 ms | 2 |

An ideal occurring in only one row cannot constrain the remaining logarithm system: that row merely defines its otherwise unused unknown. Recursively removing those large-prime singletons discarded every extra row in this small-grid comparison. Larger checks also did not establish a gain: SS-128 with bound 10,000 and radius/`b-max` 512 retained 794 rows, reducing to two after this step; SS-36 with base bound 1,000, large-prime bound 10,000 and radius/`b-max` 4,096 retained 436 rows in 3.30 seconds, reducing to its four fully smooth rows. This analysis only removes large-prime singletons; it does not certify full matrix rank or a unit projection. More raw rows alone are **not an end-to-end NFS speedup**. Region/bound selection, larger cofactor variants, special-q sieving and actual matrix integration still need development and measurement.

The cursor records search progress; it is not a certificate that no acceptable row was skipped. `grid_finished` does not mean enough independent relations exist. Status always reports `complete_nfs_logarithm_system: false`. Native special-q batches, cross-source equation deduplication, unit witnesses and matrix/field-log components are available in development. Batched/SIMD cofactor strategies, large-scale filtering, full-rank SS-128 logs and general field-target descent remain outstanding. This collector does not establish state-of-the-art NFS throughput.

## Proved-prime cofactorization

A relation collector needs the prime factors of an integer norm. Calling a probable prime a proved factor could create a false relation. The native cofactorizer therefore separates proved prime factors from unresolved pieces and checks that their exact product is the input.

```powershell
./ecdlp.exe sieve cofactor --number 1000000016000000063 --out cofactor.json
./ecdlp.exe sieve verify-cofactor cofactor.json
python scripts/audit_cofactor.py cofactor.json
```

Inputs are canonical positive decimal integers below `2^256`; one is allowed and has an empty factorization. The engine strips small primes, detects exact squares and combines native two-stage ECM with [Brent's batched-GCD Pollard rho](https://maths-people.anu.edu.au/~brent/pub/pub051.html) to split known composites. Its modular products use fixed-width Montgomery arithmetic, including composite odd moduli. GCDs operate on Montgomery residues without decoding each product; the radix is coprime to the modulus. A returned divisor is always rechecked by exact integer division.

Up to 64 bits, prime certification uses the [seven deterministic Miller–Rabin bases](https://miller-rabin.appspot.com/) `2, 325, 9375, 28178, 450775, 9780504, 1795265022`. Larger numbers must have a [Pocklington certificate](https://flintlib.org/doc/algorithms/number-theory/primality-proving.html#tests-based-on-n-1): a fully proved factor `F` of `n-1`, with `F^2 > n`, and valid Fermat/GCD witnesses for every distinct prime dividing `F`. Wider strong probable-prime tests only reject composites or guide proof attempts; passing them never certifies a factor. Pocklington proofs form a flat, numerically ordered graph referencing earlier proved primes; generation limits recursive wide-prime proof attempts to 24 levels. `fixtures/sieve-cofactor-m127.json` includes a checkable proof of `2^127-1`.

A bounded attempt can succeed partially. A successful command exit means a valid artifact was written, **not necessarily a complete factorization**: inspect its `complete` value. `verify-cofactor` verifies both complete and incomplete results; its output says which it checked. Resume into a new file with a fresh work budget:

```powershell
./ecdlp.exe sieve cofactor --number 1000000016000000063 --work 0 --out partial.json
./ecdlp.exe sieve cofactor --resume partial.json --work 10000000 --out resumed.json
```

`--work` defaults to one million charged algorithmic steps and accepts 0–one billion. This is a deterministic search-work counter, not a count of physical CPU instructions. `--seconds` defaults to 60 and accepts 1–86,400; Ctrl+C and Unix SIGTERM also request a partial result. Search checks cancellation/deadlines cooperatively. Input verification, setup, final independent verification and durable output can extend total command time. A budget end is represented in the artifact, not mistaken for a prime proof.

Resume preserves proved factors, unresolved pieces, proved auxiliary primes from `n-1` attempts, saved proper splits and a next-attempt seed. Saved splits are rechecked by exact divisibility and retained even when found inside an unfinished proof attempt. Active rho walks, ECM curve points and partially completed modular powers are not checkpointed. Resume uses the saved seed; `--seed` selects a fresh attempt's seed. Existing output files, including a resume input used as its own output, are never overwritten.

Schema `ecdlp-participant/sieve-cofactor/v1` is limited to 1 MiB, 1024 prime-proof records, 1024 split records, and 256 factors/unresolved pieces. Unknown fields, noncanonical integers, duplicate/out-of-order prime proofs and invalid splits are rejected. Every claimed prime, witness, exponent and factor/remainder product is verified using independent BigUint arithmetic before saving. The optional Python auditor uses ordinary integers, `pow` and `math.gcd` rather than native Montgomery arithmetic. Stop reasons, work counters and random seeds are telemetry; mathematical verification does not certify computational effort or checkpoint origin.

This is a native cofactorization component, not a complete NFS relation collector or a general high-performance integer-factorization package. It has no APRCL/ECPP fallback, batch cofactor scheduling, SIMD optimization, PRAC/addition-chain tuning or polynomial fast stage-two implementation yet. A hard cofactor or failed wide-prime proof remains unresolved. Ideal valuations, denominator/index/ramified-prime arithmetic, unit corrections, sieving, logarithm reconstruction and individual descent are still required before producing NFS discrete logarithms.

### Native p-1 and two-stage ECM

The sieve uses this cofactorizer in `auto` mode. It keeps Brent rho for inputs through 64 bits; wider known composites receive a short rho attempt, then ECM and remaining-budget rho fallback. The standalone command also offers `--method rho`, `--method p-1` (three small bases), and `--method ecm` (a finite number of curves) for explicit attempts without other search fallbacks. All modes still strip small primes, detect squares, require prime proofs and independently verify every returned divisor. An unresolved composite remains in the artifact when the chosen attempts end.

```powershell
./ecdlp.exe sieve cofactor --number 1000000016000000063 --method ecm --work 10000000 --out ecm-result.json
./ecdlp.exe sieve cofactor --number 212899 --method p-1 --trial-bound 2 --ecm-b1 5 --ecm-b2 11 --out pminus1-result.json
./ecdlp.exe sieve cofactor --resume partial.json --method auto --work 10000000 --out resumed-auto.json
```

`--ecm-b1` defaults to **2000**, `--ecm-b2` to **20000**, and `--ecm-curves` to **64 per unresolved composite**. The two bounds also control p-1; its three-base explicit mode does not use the curve count. Bounds require `2 <= B1 <= B2 <= 1000000`; curves accept 1–4096. Setting `B2=B1` disables stage two. These are attempt limits, not success guarantees. Recursive prime proofs can involve other composites, so all attempts share the invocation's overall work/time budget. Resume can change methods or bounds because saved progress consists of verified factors and proper splits rather than method-specific walk states.

The p-1 pass raises each base to the maximal powers of all primes through B1. If a hidden prime factor has smooth `p-1`, an exact GCD can expose it. Stage two tests each prime in `(B1,B2]` as one additional multiplier, reusing powers across successive primes. Both stages batch GCDs and replay individual intermediate residues if a batch GCD equals the entire composite. The algorithm follows the p-1 criterion described by [Pollard](https://doi.org/10.1017/S0305004100049252); GMP-ECM documents more advanced [polynomial stage-two variants](https://github.com/sethtroisi/gmp-ecm/blob/main/README).

On one matched SS-128 development grid, adding p-1 to `auto` increased raw rows from 6,662 to 7,007, but both independently audited journals filtered to the same three-equation, 30-column core. Three alternating runs had median whole-process times of 11.0 seconds for the existing `auto` route and 12.3 seconds with the extra p-1 pass. Because this sample supplied no new retained equation and made collection slower, `auto` stays unchanged. These are component diagnostics, not actual-curve solve benchmarks.

Curves use the [Suyama family described by Bernstein, Birkner, Lange and Peters, Section 5.4](https://eecm-cr-yp-to.viacache.net/eecm-20090120.pdf), with noninvertible parameter denominators and singular reductions checked by exact GCDs. A failed inversion can expose a proper divisor or reject that curve. The native walk uses [Montgomery X:Z differential formulas](https://www.hyperelliptic.org/EFD/g1p/auto-montgom-xz.html), with one setup inversion and no point inversions in either stage. Arithmetic remains fixed-width through 256-bit odd cofactors.

Stage one multiplies the point by each maximal prime power through B1. Stage two writes a candidate prime as `k*210 +/- j`, precomputes odd baby points through `j=105`, advances giant points by differential addition, and batches the projective cross-differences. Both signs share one difference when appropriate. The plan covers every prime in `(B1,B2]`, including direct continuation for the smallest primes. GCD products use bounded batches; if a product vanishes modulo the whole input, individual terms or prime-power replay can recover a hidden proper factor. Degenerate curves are discarded. Every candidate divisor is checked by exact division before it becomes saved progress.

Native tests compare Suyama setup and scalar multiplication against separate affine BigUint group arithmetic over exhaustive small-field scalars and all four supported limb widths. A causal test uses a curve whose post-stage-one point orders are **419 and 821**: B1=10/B2=200 fails, while B2=500 must find the 419-order side through baby/giant continuation. Process tests exercise the same case through the public CLI, changing methods on resume, and structural/work limits. This checks actual stage-two search rather than merely finding a small factor during setup.

For a reproducible small comparison, run the packaged benchmark script:

```powershell
python scripts/bench_cofactor.py --binary ./ecdlp.exe --directory cofactor-comparison
```

It tests three seeds on five products of a 32–48-bit prime and `2^89-1`, auditing every complete/incomplete result independently. Optionally add `--baseline PATH_TO_PREVIOUS_NATIVE_EXECUTABLE` to compare against an earlier rho-only build. A single serial check on an Intel Core Ultra 7 155H, Windows x64, using 10 million charged steps and two seconds per attempt, completed all 15 inputs with the combined strategy in **0.547 s** total, versus **11/15 in 2.210 s** for the previous native rho implementation. Timings include subprocess startup, setup, prime proofs, verification and output. Host load was uncontrolled, and the input family is deliberately small. This is not a comparison with optimized GMP-ECM, a general speedup guarantee or an NFS relation-throughput measurement.

## Full Schirokauer vectors

Ideal factorizations determine an algebraic element only up to a unit. NFS logarithm relations must account for those units. The client now computes exact **full coefficient vectors** for the current SS polynomials, using the subgroup order `ell` (not the target field characteristic `p`):

```powershell
./ecdlp.exe sieve schirokauer --polynomial ss128-polynomial.json --coefficients=1,-2 --out ss128-maps.json
./ecdlp.exe sieve verify-schirokauer ss128-maps.json
python scripts/audit_schirokauer.py ss128-maps.json
```

The input is the integer polynomial `1-2*X`. Coefficients are ascending, canonical signed decimal strings; 1–7 coefficients of at most 256 bits each are accepted. The same polynomial is evaluated on both number-field sides. `fixtures/sieve-schirokauer-ss128.json` is a fixed audited example. Output files are never overwritten, input certificates are limited to 64 KiB, and unknown fields are rejected. The artifact embeds the polynomial certificate and its canonical identity.

For each side, let `d` be its common irreducible factor degree modulo `ell`, and set `e=ell^d-1`. The tool computes `(a(X)^e-1)/ell` in the quotient by the defining polynomial, with the numerator calculated modulo `ell^2`. **Every coefficient must be exactly divisible by ell.** Elements that are not units modulo ell are rejected; integer division is never rounded. For the supported quartic, factor degree is one if `ell=1 mod 8`, and two otherwise. On the quadratic side, its discriminant determines degree one or two. A leading coefficient divisible by ell, or a quadratic discriminant divisible by ell, is rejected.

This is the full unscaled coefficient form of the [Schirokauer-map construction used in NFS](https://site.uottawa.ca/~cadams/papers/prepro/paper_64.pdf). The output has four coordinates on `f` and two on `g`, each reduced modulo ell. It is additive on multiplication and vanishes on ell-th powers. The nonmonic quadratic is normalized using its leading coefficient's inverse **modulo ell squared**, not merely modulo ell. This is legitimate at ell because that leading coefficient is invertible there.

The native implementation uses allocation-free fixed arrays in the multiplication/squaring loop, fixed-width Montgomery arithmetic modulo ell squared, specialized squaring, and zero/one/minus-one coefficient shortcuts. Coefficient conversion, exponents and final exact divisions use BigInt/BigUint at the boundaries. The independent Python auditor instead uses ordinary integer polynomial division and right-to-left exponentiation; it verifies the same vectors without using native Montgomery code.

The certificate also gives conservative upper bounds for the **maximal-order number-field class numbers**, and checks that each is smaller than the known prime ell. These are not exact class numbers. [Minkowski's bound](https://www.mit.edu/~anser/files/18_785.pdf) gives an integral ideal representative of norm at most `M=ceil(sqrt(abs(D)))` in each class for these signatures, since the signature-dependent constant is below one and the field discriminant divides the polynomial discriminant. A degree-`k` field has at most `d_k(m)` ideals of norm `m`; summing gives the integer upper bound `M*(1+bit_length(M))^(k-1)`. This uses no floating-point estimate and establishes coprimality to ell for all three published SS fields. It does not resolve conductor or bad-prime valuations.

The `unit_rank` field is the number field's Dirichlet unit rank, **not a certificate that the returned coordinates form a unit basis**. Tests exhibit a nonzero map for the explicit quartic unit `1+X-X^3` on every supported SS curve. Separate certificates below establish rank-one unit projections for all three SS curves: compact Pell witnesses for SS-36/52 and a relation-derived witness for SS-128. The full-vector artifact alone does not establish them. Full-rank SS-128 logarithm reconstruction remains missing. These vector files cannot be submitted as participant proofs or used as complete NFS relations.

## Certified unit-map projections

Factoring an algebraic element into ideals loses its unit multiplier. A usable NFS logarithm equation needs additional coordinates that account for those units. Merely selecting an arbitrary coordinate from a full Schirokauer vector does not prove it works. The client can now prove that a selected coordinate is nonzero on a global unit, then normalize that coordinate so the witness unit maps to one.

```powershell
./ecdlp.exe sieve unit-maps --polynomial ss36-polynomial.json --out ss36-unit-maps.json
./ecdlp.exe sieve verify-unit-maps ss36-unit-maps.json
python scripts/audit_units.py ss36-unit-maps.json
./ecdlp.exe sieve project-maps --unit-maps ss36-unit-maps.json --coefficients=2,3 --out projected.json
./ecdlp.exe sieve verify-projected-maps projected.json
python scripts/audit_units.py projected.json
```

`project-maps` accepts the same 1–7 canonical signed decimal coefficients as the full-map command. It stores both full vectors and the two normalized values in a self-contained artifact. It refuses an unfinished unit witness or an input that is not a unit modulo ell. The result is a pair of correction coordinates, **not a discrete logarithm**. No relation matrix, logarithm normalization, descent or participant proof is produced by these commands.

Both supported number fields have unit rank one and torsion order prime to ell. A nonzero Schirokauer image of any global unit therefore proves that coordinate injective on the units modulo ell-th powers. The witness need not generate the whole integer unit group. If the chosen coordinate has value `s` on the witness, the normalized projection is `s^(-1)*coordinate mod ell`. The certificate checks this inverse as well as the vector and coordinate index. The existing conservative class-number bounds also establish coprimality to ell; this does not settle general exceptional ideals or individual logarithms.

On the quartic side, `epsilon=1+X-X^3` is an explicit unit with resultant norm one. On the real-quadratic side, write `D=u^2-4*c*v^2` and `sqrt(D)=u+2*v*alpha`. A [continued-fraction Pell identity](https://crypto.stanford.edu/pbc/notes/contfrac/pell.html) supplies integers `x,y` with `x^2-D*y^2=(-1)^t`, where `t` is the first period length. Then `x+y*sqrt(D)` is a global unit, represented as `(x+u*y)+(2*v*y)*alpha`.

That unit can have an enormous integer expansion. The implementation never builds it: it keeps the complete-quotient state `(m,d,a)` in exact 128-bit integers and four convergent residues modulo `ell^2`. It replays the usual integer recurrence from `m=0,d=1,a=floor(sqrt(D))` to the first return to `d=1`. The period identity proves the **exact** global norm; a norm congruence alone would not. Its modular convergents then provide the input to the full map. Native modular recurrence uses fixed-width arrays and scalar doubling/addition without allocations in the term loop. The Python auditor independently replays with ordinary integers and generic quotient-ring exponentiation. Native small-discriminant tests also expand exact convergents and check the Pell equation for both norm signs at every supported residue width.

On the local Windows x64 Intel Core Ultra 7 155H, a single native process check, including final witness verification and output, took about 46 ms for SS-36's 508,820-term period and 654 ms for SS-52's 10,275,941-term period. Their certificates are 1,669 and 1,802 bytes. Independent Python audits checked both, including norm signs `+1` and `-1`; fixed examples are included as `fixtures/sieve-unit-maps-ss-36.json` and `fixtures/sieve-unit-maps-ss-52.json`. Their selected coordinate indices are `[1,0]`, with separately verified normalization factors. These are reference-component measurements, not comparisons with specialized unit software or NFS performance results.

`--work` defaults to one million **additional** continued-fraction terms. SS-52 needs a larger budget, for example `--work 20000000`. An unfinished result has `unit_maps_certified:false` and can be resumed into a fresh output:

```powershell
./ecdlp.exe sieve unit-maps --resume unfinished-unit-maps.json --work 20000000 --out continued-unit-maps.json
```

A closed period with a zero unit image reports `zero-unit-map` and cannot be used for projection; repeating powers of that witness does not fix a zero image. A different witness or method is required.

The total limit is 100 million terms. `--seconds` bounds the continuation loop, checking time and cancellation at least every 1,024 terms; startup replay, final verification and durable output can extend wall time. Ctrl+C saves a valid prefix. Resume verifies the entire saved prefix before continuing, so repeated short resumes repeat that verification cost. Outputs never overwrite previous files. Inputs are bounded to 64 KiB and reject unknown fields. Schema `ecdlp-participant/sieve-unit-maps/v1`, method `phi8-pell-continued-fraction/v1`, binds the polynomial, exact prefix/first-period state, norm sign, unit residues, maps, projections and inverses. `ecdlp-participant/sieve-projected-maps/v1` embeds the complete witness and recomputes the input maps and projections.

This linear-period method is a **bounded reference route**, not scalable general unit infrastructure. SS-128 remained incomplete after the measured one-million-term prefix; that unfinished Pell artifact cannot be used. The separate relation-derived route below now certifies an SS-128 unit projection without finishing the period. Compact infrastructure algorithms, wider unit ranks for tower fields and independent complete finite-field solves remain required. The native NFS/TNFS objective is still unfinished.

## From collected relations to logarithm equations

The client now exports actual unit-corrected equations from a verified relation journal. This connects collection to the linear solver. It requires complete unit witnesses, now available for SS-36, SS-52 and SS-128. An unfinished Pell prefix is still refused.

```powershell
./ecdlp.exe sieve build-log-system --relations ss36-relations --unit-maps fixtures/sieve-unit-maps-ss-36.json --directory ss36-log-system
./ecdlp.exe sieve verify-log-system ss36-log-system
python scripts/audit_log_system.py ss36-log-system
./ecdlp.exe sieve linear --system ss36-log-system/system.json --mode solve --filter --out affine-model.json
./ecdlp.exe sieve verify-linear --system ss36-log-system/system.json --certificate affine-model.json
```

An exact solution of these equations is an **affine model**, not yet recovered factor-base logarithms. There can be many solutions. No rank or uniqueness certificate, individual logarithm descent, or original-curve proof follows from a zero residual. Every bundle explicitly reports `full_field_logs_certified:false` and `complete_nfs:false`.

The builder derives Frobenius-compatible projections from the full certified unit vectors. On `f`, it uses coefficient difference `v[1]-v[3]`; on `g`, it uses `v[1]`. Each functional is normalized by its nonzero value on the corresponding witness unit. These projections differ from the selected-coordinate projections returned by `project-maps`. They must not be interchanged. Both new functionals negate under the automorphism that realizes finite-field Frobenius: `X -> X^3` on `f`, and `X -> -u/v-X` on `g`.

For the published parameters, `p=3 mod 8`, `p+1=4*ell`, and the common finite-field root satisfies `alpha^4=-1`. The builder verifies these identities and both Frobenius embeddings. Write `epsilon=1+alpha-alpha^3`. Its relative norm is `-1`, and `G=epsilon^8` is checked to be a nontrivial element of order ell. Normalize the ell-primary field logarithm by `psi(G)=1`, so `psi(epsilon)=1/8` modulo ell. This fixes the quartic unit correction; the quadratic witness logarithm remains an unknown `kappa_g`.

Conjugate ordinary ideals share one signed column: quartic roots pair as `r <-> r^3`, quadratic roots as `r <-> -1/r`. The smaller root names the column and the other receives the opposite sign. The quartic ramified prime at two is fixed by the automorphism, so its logarithm is zero modulo odd ell. For the quadratic denominator ideal `J=(v,v*alpha+u)`, `(alpha)=Jbar/J`, while `Jbar*J=(v)`. Rational elements have zero anti-invariant map and zero ell-primary field logarithm. Since alpha has order eight in the finite field, the corrected ideal logarithm satisfies `L(J)=kappa_g*lambda_g(alpha)/2`.

Consequently a collected element `gamma=a+b*X` yields the exact equation, modulo ell:

```text
sum_f e*L_f - sum_g e*L_g
  - (lambda_g(gamma) - lambda_g(alpha)/2)*kappa_g
  = -lambda_f(gamma)/8
```

Rows are scaled to make the first nonzero coefficient one, then exact duplicate equations are removed. This prevents sign-equivalent conjugate rows from being counted as independent progress. A zero row with a nonzero constant is rejected. Columns include accepted large-prime ideals; this export does not assert that collection supplies enough independent equations.

The fresh output directory contains `source.json` (a checked snapshot), `system.json` (v2 sparse coefficients), and `log-context.json` (the complete unit proof, field generator, columns, hashes and row accounting). The context is written last. Verification rebuilds every equation from the snapshot and witness; it needs no original collection directory. The independent Python auditor repeats the ideal signs, projections, denominator correction, normalization and hashes using ordinary integer arithmetic. Snapshot validation proves the saved rows mathematically, rather than proving that every possible grid candidate was collected. Limits are 64 MiB per file, 100,000 source rows, one million supplied ideal terms including exceptional terms, and the ordinary linear-system bounds. Existing output directories are never overwritten.

### Combine collection jobs

Several collectors can contribute to the same precomputation. Stop each collector before taking its snapshot, then pass their directories together:

```powershell
./ecdlp.exe sieve build-log-system --relations rectangular-job special-q-job-1 special-q-job-2 --unit-maps fixtures/sieve-unit-class-ss128.json --directory combined-system
./ecdlp.exe sieve verify-log-system combined-system
python scripts/audit_log_system.py combined-system
```

All inputs must use the same polynomial and a compatible, complete unit witness. Factor-base bounds, special-q ideals and collection regions can differ. Each original manifest is preserved, and its rows are mathematically checked before equations are combined. Columns represent the union of encountered ideal orbits. Scale-normalized equations are compared exactly across all jobs, so overlapping work and repeated snapshots do not inflate the equation count.

For files transferred from another machine, use `--snapshots first-source.json second-source.json`, alone or alongside `--relations`. The default format accepts single manifest/rows snapshots. `--compact-sources` also accepts and flattens existing aggregate source files. Journals precede snapshots in the source array, and order within each argument is retained. Default output retains the original v1 source/context representation for one input and `sieve-relation-sources/v1` with a `sieve-log-system/v2` context for multiple inputs. The context binds each logical source hash and the original source/row position of every retained equation. The native verifier and Python auditor reconstruct these references.

The aggregate can be relocated and passed to the existing affine solver, rank verifier, field-log certification and descent commands. It needs no original journals. Default output permits 64 sources; compact output permits 4,096. Both enforce 200,000 total rows, four million supplied terms and 256 MiB per logarithm artifact. A partial output folder has no valid final context and is never silently reused. Combining sources supplies equations; full rank and the complete NFS pipeline still require separate evidence.

### Remove isolated large primes before linear algebra

A large-prime ideal that appears in only one equation supplies no constraint on the other unknowns: its own logarithm can absorb that equation. Removing that equation can leave another large prime isolated, so repeat until none remain. The builder can perform this pruning while retaining ordinary, independently verifiable source rows:

```powershell
./ecdlp.exe sieve build-log-system --compact-sources --prune-singletons --batch ss128-batch --unit-maps fixtures/sieve-unit-class-ss128.json --directory connected-system
./ecdlp.exe sieve verify-log-system connected-system
python scripts/audit_log_system.py connected-system
```

The default protects the quadratic unit coordinate and all ideal primes up to the largest input factor-base bound. `--core-bound 10000`, for example, protects only ideals through 10,000; it must accompany `--prune-singletons` and cannot exceed that input bound. Ideals above the chosen bound are subject to pruning, even if some input factor bases contain them. The queue algorithm takes time linear in the normalized matrix's nonzero count.

All supplied relations are mathematically checked first, including those later discarded. Frobenius folding, unit corrections and exact normalized-equation deduplication precede pruning, so copies of one equation cannot manufacture a cycle. When pruning removes equations, the builder retains one original relation witnessing each surviving equation, preserves its original manifest and journal grid index, removes empty sources and rebuilds the normal three-file bundle. Selected snapshots have new hashes reflecting their selected rows. Original journals are untouched. A no-op preserves the usual artifact bytes; an empty core is refused before creating the output directory.

The JSON status adds `pruning` counts for input rows, unique equations, columns, discarded equations and the retained result. `input_large_prime_columns` counts ideal columns above the chosen protection bound. These are collection diagnostics, not a rank certificate. The portable verifier and independent auditor reconstruct the selected equations without trusting the pruning algorithm. Discarded relations can still be useful later for recovering peripheral ideal logs; keep the original collection journals.

The existing source-count, row, term and byte limits apply **before** pruning. This option neither provides streaming beyond those limits nor combines rows, proves full rank or recovers field logs. In a real SS-128 sample, 6,796 raw rows became 4,399 unique equations; default pruning left 104 equations with 870 columns. A wider sample and independent fixed-point comparisons are recorded in [relation-core validation](validation-relation-core.json). Both remain underconstrained: increasing raw collection counts alone does not complete precomputation.

### Compact sources for larger campaigns

Many collection jobs use the same factor base. Compact output stores each distinct base once and lets the job manifests refer to its pool index:

```powershell
./ecdlp.exe sieve build-log-system --compact-sources --batch ss128-batch --unit-maps fixtures/sieve-unit-class-ss128.json --directory compact-system
./ecdlp.exe sieve verify-log-system compact-system
python scripts/audit_log_system.py compact-system
```

The source file uses `ecdlp-participant/sieve-relation-sources/v2`. Its `factor_bases` array contains the complete verified bases; each entry in `sources` retains its manifest parameters and every row, with `manifest.factor_base` holding the index. Pool entries appear in first-use order. Distinct bounds, polynomials or root tables remain distinct values. Exact canonical bytes decide equality; hashes only locate candidates. Duplicate or unused pool entries, invalid indexes and noncanonical pool ordering are refused.

Native storage shares immutable base objects in memory and verifies each pooled base once. A verification token is bound to that exact object before any relation can use its root table. Every row still undergoes the ordinary norm, ideal, map and ordering checks. The independent Python auditor verifies each pool entry and checks its exact value before cache reuse, then rebuilds all equations and provenance. Logical source hashes retain the original expanded-snapshot definition, so they can be compared across formats. The parent source hash binds the actual pooled representation. Equation normalization and residual/rank requirements are unchanged.

Compact source files are streamed with bounded buffers and written without JSON indentation. The byte limit includes the trailing newline. To combine transferred aggregates or individual snapshots, use the same flag:

```powershell
./ecdlp.exe sieve build-log-system --compact-sources --snapshots first/source.json second/source.json --unit-maps fixtures/sieve-unit-class-ss128.json --directory merged-system
```

Logical sources are flattened in input order. Their manifests and rows stay intact; normalized equation deduplication happens after verification. The 4,096-source cap applies after flattening, and the existing total row/term/byte limits still apply. Field-log certification preserves compact source files, and a certified compact basis can be loaded by the existing descent/target commands. Extra relation inputs for `extend-field-logs --snapshots` retain that command's original single-snapshot format.

[Compact-source validation](validation-compact-sources.json) records three alternating-order exports and replays on the local Intel Core Ultra 7 155H. The same 22 nonempty SS-128 sources supplied 32 rows and produced byte-identical systems with 16 equations and 184 columns. Complete CLI times include validation and writes; caches were warm and CPU affinity was not pinned.

| Measurement | Default sources | Compact sources |
| --- | ---: | ---: |
| Source file size | 30,005,593 bytes | 334,172 bytes |
| Median construction | 2.427 s | 2.185 s |
| Median replay | 1.768 s | 1.410 s |

The compact source is 98.9% smaller; construction and replay medians are about 10.0% and 20.2% lower on this sample. A separate 72-job campaign supplied 1,823 checked rows and 926 distinct equations with 4,053 columns in a 1,721,372-byte source file. It exceeds the default source-count limit but remains underconstrained. The existing full-rank SS-36 system also certifies and replays with compact sources, retaining its exact system, solution and rank witness. Shared child-journal storage, larger linear-system limits, full-rank SS-128 collection and complete NFS/TNFS remain outstanding.

[Aggregate validation](validation-multi-source.json) records a real 26,757-equation SS-36 system reconstructed exactly from two snapshots, with 9,545 ideal logarithms certified after full native rank replay. The Python check rebuilds all aggregate equations and values; the unchanged rank/system/solution files are pinned to their earlier complete independent rank audit. A separate merge of five actual SS-128 journals supplies 133 rows, 88 distinct equations and 623 columns, with 45 duplicates removed. Native and independent replay pass, but that system is underconstrained. These are integration checks, with no comparative throughput or complete NFS claim.

On the local Intel Core Ultra 7 155H, the saved SS-36 large-prime sample's 4,618 rows produced 2,309 distinct equations and 5,043 columns. Construction took about 0.38 seconds and independent Python auditing 4.56 seconds. Degree-one/two filtering eliminated all equations, leaving 2,734 free variables; an exact affine model took about 0.04 seconds including verification and output. SS-52's 4,784 rows similarly gave 2,392 equations, 5,828 columns and 3,436 free variables; construction took 0.74 seconds, Python auditing 9.89 seconds, and model recovery 0.04 seconds. These are single process measurements on saved samples, not NFS solves or comparisons with another implementation.

### Coalesce mathematical witnesses across many batches

Development builds can combine more than 4,096 logical input sources when their rows share factor bases. This is useful when individual batches already occupy the compact source-count limit:

```powershell
./ecdlp.exe sieve build-log-system --compact-sources --coalesce-sources --snapshots first/source.json second/source.json --unit-maps fixtures/sieve-unit-class-ss128.json --directory combined-system
./ecdlp.exe sieve verify-log-system combined-system
python scripts/audit_log_system.py combined-system
```

Every original manifest and row is checked before rewriting or deduplication. Exact canonical factor-base values define groups; equal root tables with different bounds remain distinct bases. Within a group, rows at the same physical `(a,b)` position must have exactly equal factors, norms and maps. The builder discards duplicate physical rows, chooses a rectangular grid containing the retained positions, recalculates their indexes, and orders them by `b` then `a`. A group's large-prime bound, multiplicity and cofactor-work allowance become the maxima of its verified inputs. This only widens admissible metadata; it supplies no factors or logarithms. The ordinary source verifier then checks the derived rows under the new manifests.

The output is a **new mathematical witness**, not preserved collection provenance. Special-q, root-strip and cofactor-seed settings are removed from the derived manifests. Original journal indexes and source hashes are replaced, and the original input journals/files remain available for collection history and resume. The existing portable source/system/context schemas are used. Normalized equations and their constants are preserved, while row order and artifact hashes can change. Certificates bound to a changed system hash must be regenerated. Recoalescing a derived bundle is deterministic and idempotent.

JSON status adds `coalescing` counts for input sources/rows/terms, duplicate physical rows and retained sources/rows/terms. Supplied-term counts include the usual two exceptional terms per row. The 100,000-row and one-million-term limits apply to **all original input rows before deduplication**; each input and output artifact remains bounded to 64 MiB. Output still permits at most 4,096 exact base groups. This option does not provide unlimited streaming or establish matrix rank.

Coalescing can precede `--prune-singletons`. When mixing base bounds, default pruning protects the largest bound; choose `--core-bound` explicitly if a lower protected base is intended. [Validation](validation-coalesced-sources.json) records source-cap, mixed-region, mathematical forgery and large SS-128 combination checks. Full-rank field logarithms and complete NFS/TNFS remain unfinished.

In the recorded SS-128 merge, 6,732 original manifests with 35,661 rows become two derived sources with 33,483 physical rows. Their 31,778 distinct equations exactly match the union of the original systems. Both the current and previous executable verify the result, and the independent auditor reconstructs every equation. Pruning above 100,000 retains 161 equations with 1,274 columns; independent exact elimination proves row rank 161, leaving 1,113 free variables. The native full-column-rank prover correctly refuses a certificate. Combining the three earlier campaigns increases retained row rank from 155 to 161; the added fully smooth pilot supplies no further surviving core equations. This removes an aggregation barrier, while the full-rank precomputation remains open.

### Filter campaigns before applying portable output limits

Development builds provide `filter-relations` for campaigns whose combined raw rows exceed the ordinary builder's limits. It verifies the inputs, removes duplicate normalized equations, and discards equations with a large-prime column that appears only once. Removing one equation can expose another singleton, so filtering continues to a fixed point. Ideals through the explicit `--core-bound` and the quadratic-unit column are protected.

```powershell
./ecdlp.exe sieve filter-relations --batch first-batch second-batch --snapshots transferred/source.json --unit-maps fixtures/sieve-unit-class-ss128.json --core-bound 100000 --directory filtered-system --seconds 600
./ecdlp.exe sieve verify-log-system filtered-system
python scripts/audit_log_system.py filtered-system
```

Use `--relations` for stopped standalone journals, `--batch` for stopped special-q batches, and `--snapshots` for portable inputs. Several paths can follow each option. Batch imports hold the batch lock and require every present child manifest to match its saved plan. Journal imports take the collection lock, check every frame and row, and refuse incomplete tails without repairing them. Resume the collector first if a journal needs recovery.

Every supplied row is mathematically verified, including duplicates and rows later discarded. A shared normalizer preserves the builder's exact Frobenius signs, unit corrections, row scale and right-hand side. Hashes index possible duplicates; complete canonical equations decide equality. Full row payloads and coefficients are written to a temporary disk spool. Trusted in-memory record digests protect later reads, and compact incidence arrays support the large-prime graph. Memory still grows with the bounded graph, base pool and current portable input file; this is not a constant-memory filter.

Default import limits are two million supplied rows, twenty million supplied factor terms, one million distinct large-prime columns and 4 GiB of spool data. Change them with `--max-rows`, `--max-terms`, `--max-columns` and `--max-spool-bytes`. Row/term limits count the original supplied data **before deduplication**. At most 100,000 logical sources are imported; the exact base pool remains bounded to 4,096 values and 64 MiB of canonical base bytes. Each portable JSON input retains its existing schema, row/term and 64 MiB bounds. Journals are streamed frame by frame and may exceed the old snapshot byte limit.

After peeling, selected witnesses are coalesced and verified again. Output uses the existing compact source/system/context formats. Larger bundles require a client with the raised limits; earlier clients may reject them despite the unchanged schema. The bounded limits are 200,000 rows, four million supplied terms, 200,000 matrix columns and 256 MiB per logarithm artifact. Ordinary sieve inputs and individual journals retain their 64 MiB read limit. An oversized retained core is rejected; it is never silently truncated. Derived indexes and source identities replace collection provenance, while the original inputs remain untouched. The mathematical-input hash in status identifies the ordered verified manifest/row stream, not original journal history.

The filter is restart-only. `--seconds` and Ctrl+C request a stop before publication; an individual parse, arithmetic operation or synchronized write can extend wall time. Normal exits attempt to remove the private `ecdlp-filter-*.tmp` spool. A forced process exit can leave that file behind; it is not trusted or reused. Rerun from the original inputs. The context is published last, so a partial output folder is not a verified bundle; use a fresh output folder after an interrupted publication.

Three alternating-order trials imported the same saved SS-128 campaign: 33,483 rows and 418,433 supplied terms. All paths produced the same 161-equation, 1,274-column core, checked by both executables and the independent Python auditor. Existing builder artifacts also remained byte-identical after the shared normalizer refactor.

| Path | Median complete CLI time | Median peak working set |
| --- | ---: | ---: |
| Previous builder plus pruning (`f779432`) | 44.687 s | 255.73 MiB |
| Current builder plus pruning | 38.016 s | 255.33 MiB |
| Current disk-backed filter | 14.425 s | 260.81 MiB |

The filter's peak memory is slightly higher on this portable-input sample. Times include mathematical input verification and durable output; caches were not flushed, affinity was not pinned, and all samples are retained. Four copies of the campaign supplied 133,932 rows and 1,673,732 terms, exceeding the old raw limits. The filter verified them in 70.144 seconds, removed 102,154 duplicate equations and used the same 56,836,336 spool bytes. Repetition adds no independent rank. The old builder refuses this input; its failure time is not a successful-processing comparison.

For an offline **rank diagnostic** after native and independent equation verification, run `python scripts/diagnose_log_rank.py filtered-system --core-bound 100000 --target-columns 9596` for the selected SS-128 field. The script computes exact modular row ranks for the supplied matrix and its large-prime-only submatrix; their difference counts independent constraints on the protected base. The target-column count must come from the separately established complete base, because columns absent from a filtered system are still unsolved. The default checks at most 2,000 rows and clearly reports when that is only a prefix. `--max-rows` and `--max-entries` bound elimination size; `--seconds` bounds the elimination phase after reading the verified files. A diagnostic rank is not a portable rank certificate, recovered ideal logarithms, a curve solve or a benchmark result. Use `sieve rank` and `verify-rank` to certify full column rank when sufficient relations exist.

[Validation](validation-stream-filter.json) records every sample, process CPU/memory measurements, large-input checks, independent graph oracles, corruption rejection and compatibility evidence. Singleton-free equations can still be dependent or underconstrained. Full-rank field logarithms, larger retained artifacts, resumable filtering and complete NFS/TNFS remain unfinished.

### What the larger SS-128 campaign established

An additional 1,920 completed shaped jobs scanned 468,844,544 positions and produced 17,889 raw rows. Every new row passed independent integer norm, ideal-branch and Schirokauer-map checks. A larger active base and a manual refinement aimed at rare quadratic columns were also tested. These are offline field-precomputation experiments; they did not recover or submit a daily answer.

| Combined retained system | Independent row rank | Columns | Free variables |
| --- | ---: | ---: | ---: |
| Earlier campaigns | 161 | 1,274 | 1,113 |
| Broader shaped collection | 185 | 1,424 | 1,239 |
| After degree-targeted refinement | 192 | 1,468 | 1,276 |

The additional rows increase the number of unknowns faster than the rank. The native rank command correctly refuses to certify the final system. The manual refinement uses existing verified batch plans; it is a research experiment, not an automatic adaptive-scheduling feature. [Measurements and validation scope](validation-connected-ss128.json) distinguish original collection records from derived mathematical witnesses.

One exclusion in ordinary-only mode is particularly costly here. The quadratic leading coefficient is divisible by 3, and coprimality rules exclude half of the primitive coordinate pairs modulo 3. The opt-in `--quadratic-exceptions` mode now supplies explicit finite/projective branches, denominator corrections, ramified/inert contributions and conductor handling. The [arithmetic guide](quadratic-exceptions-design.md) and `python scripts/audit_quadratic_local.py` describe the rules and independent oracle. This arithmetic change is separate from the campaign above; its effect on retained rank must be measured with newly collected and verified rows.

## Linear systems and certificates

Relations give equations between unknown logarithms, modulo the curve's prime subgroup order. The linear component accepts sparse signed integers or full-width modular coefficients, uses fixed-width Montgomery arithmetic, and either solves `A*x=b` or finds a nonzero vector with `A*x=0`. Both modes accept rectangular matrices. The `curve` selects a published subgroup modulus, rather than accepting an unverified user-supplied prime.

Try the included four-variable SS-128 example from a release or source checkout:

```powershell
./ecdlp.exe sieve linear --system fixtures/sieve-linear-ss128.json --mode solve --out linear-certificate.json
./ecdlp.exe sieve verify-linear --system fixtures/sieve-linear-ss128.json --certificate linear-certificate.json
```

Its unique answer is `[2, 3, 5, 7]`. This is a constructed linear system, not an SS-128 discrete logarithm. The solver checks its residual using native arithmetic, then checks every original input equation again using independent BigUint arithmetic before saving anything. `verify-linear` uses the latter path without repeating the randomized computation. The certificate binds the canonical parsed system with SHA-256, the mode, curve and reduced solution vector. Output files are never overwritten. Computation statistics are telemetry, not a verified performance claim.

Input JSON has a schema, curve ID, `columns`, `rows`, and an optional `rhs`. Each row is a list of `[zero_based_column, coefficient]` pairs. Schema `ecdlp-participant/sieve-linear-system/v1` accepts signed 64-bit JSON integers only and preserves existing certificate hashes. Schema `ecdlp-participant/sieve-linear-system/v2` also accepts reduced lowercase hexadecimal strings for full-width coefficients. Repeated columns are combined modulo the subgroup order, including cancellations. Hexadecimal coefficients, right-hand-side values and certificate vector entries have no `0x`, leading zeros or sign; zero is `"0"`. Values at or above the modulus are rejected. `solve` requires one RHS value per row. `kernel` requires an absent/null RHS. An empty row is valid; zero-dimensional matrices are rejected.

Linear-system inputs are limited to 256 MiB, 200,000 rows, 200,000 columns and four million supplied coefficient entries. Matrix storage is compressed sparse row form, with no dense matrix or saved Krylov basis. Working storage grows linearly with the dimensions and coefficient count; these are structural limits, not a byte-accurate RAM quota. Scalar attempts perform a linear number of sparse matrix products; Wiedemann additionally needs quadratic recurrence work in the column dimension. A product also visits the row offsets. Runtime can be large even for inputs within the limits.

## Replayable full-column-rank certificates

A residual certificate proves that a vector satisfies the equations. It does not show whether another vector also satisfies them. The separate rank command can now prove that the coefficient matrix has full column rank. Together, a valid affine residual and a valid full-column-rank certificate establish a unique solution of that particular system. Rank alone does not prove consistency; an inconsistent system can still have full column rank.

```powershell
./ecdlp.exe sieve rank --system fixtures/sieve-linear-ss128.json --out rank.json
./ecdlp.exe sieve verify-rank --system fixtures/sieve-linear-ss128.json --certificate rank.json
python scripts/audit_rank.py fixtures/sieve-linear-ss128.json rank.json
```

The included `fixtures/sieve-rank-ss128.json` is a fixed example. These commands work with both sparse input schemas and all 18 published subgroup moduli. Add `--filter` when building a rank certificate to replay bounded degree-one/two/three elimination first. No certificate is written if the core has a free column, fewer rows than columns, a stopped computation, or an exhausted witness search. Search exhaustion or early convergence does not prove rank deficiency. Some full-rank matrices may not yield this particular kind of witness within the chosen attempts.

For a core with n columns, the witness stores a nonzero row diagonal `D`, a starting vector and n nonzero Gram entries. The verifier independently reconstructs `B=Aᵀ D A` through sparse applications and repeats the exact conjugate-gradient recurrence. It requires every intermediate residual norm and direction denominator to be nonzero, rejects convergence before n directions, checks every saved Gram entry, and requires a zero residual at the end. The exact recurrence makes the directions mutually B-conjugate. Their Gram matrix is therefore diagonal with n nonzero entries, proving those directions independent and B nonsingular. Since `rank(B) <= rank(A) <= n`, the core has full column rank. This argument uses no probabilistic acceptance threshold or floating-point tolerance; random choices only help find a witness.

When filtering is enabled, every nonzero elimination pivot adds one to the core rank. The verifier recomputes the complete reduction and requires no free columns and `pivots + core_columns == original_columns`. A fully eliminated core uses an explicit elimination witness. The certificate binds the canonical original system, curve, filter choice, pivot count, core dimensions and a streamed core hash. Witness values use the same canonical reduced hexadecimal format as linear vectors. Core hashes use decoded residues, so replay does not depend on native limb width. Unknown fields and unsupported schema/method versions are rejected.

Schema `ecdlp-participant/sieve-rank-certificate/v1` requires the original system file for verification. Method `filtered-normal-cg-replay/v1` replays the earlier degree-one/two filter, so existing certificates remain verifiable. New filtered certificates use method `filtered-normal-cg-replay/v2` and replay bounded degree-three elimination; unfiltered certificates retain v1. Neither method alters existing residual certificates. Rank generation accepts the same `--attempts`, `--seed` and `--seconds` bounds as the linear command; verification accepts `--seconds` and performs a full replay, rather than a quick checksum check. Ctrl+C requests a cooperative stop. Parsing, an individual operation and final synchronized output can extend wall time. Outputs never overwrite files. Input bounds match the linear component; native work and witness storage remain linear in sparse size and dimensions. Rank computation is not checkpointed.

The Python auditor independently combines original coefficients, repeats deterministic sparse filtering and uses ordinary integer products and modular inverses for the entire recurrence. For cores through 32 columns, it also explicitly checks every cross-Gram entry. A large audit can take substantially longer than native replay. Native tests compare accepted claims against independent dense elimination over exhaustive small rectangular fields, cover all published subgroup widths, check replay across limb widths, and reject malformed or changed witnesses. These certificates do not by themselves certify field logarithms, individual descent or a participant proof.

The real SS-36 sample described below now also has a generated, natively replayed and independently Python-audited full-column-rank certificate: 582 pivots plus an 8,964-column conjugate core establish rank 9,546 for its 26,757-equation system. The certificate is 835,593 bytes. Its system hash matches the independently checked affine solution, so that solution is unique. The ordinary rank command continues to report `field_logs_certified:false`; the combined artifact below performs the additional reconstruction checks.

## Relation-derived quadratic unit classes

The client can certify a quadratic unit-map basis without expanding a fundamental unit or walking its full continued-fraction period:

```powershell
./ecdlp.exe sieve unit-class --relations collected-relations --out unit-class.json --seconds 600
./ecdlp.exe sieve verify-unit-class unit-class.json
python scripts/audit_unit_class.py unit-class.json
```

The native affine fallback now accepts subgroup moduli through nine 64-bit limbs, matching the sparse linear solver's supported widths. This removes a setup restriction for larger SS curves; it does not guarantee enough relations for a unit certificate. A [complete SS-192 selected-field pure-smooth grid and a two-large-prime pilot](validation/ss192-units-2026-12-22/README.md) retained 10 and 534 verified rows respectively. Neither yielded a unit certificate.

### Quadratic-only collection and the SS-128 witness

Starting with v0.6.0, unit setup can collect quadratic relations without also factoring the quartic norm. The unit proof uses only the quadratic ideal divisor and map, so imposing quartic smoothness wastes candidates. Create a separate journal with `--quadratic-only`; omit creation options to resume it:

```powershell
./ecdlp.exe sieve collect-relations --factor-base ss128-base.json --quadratic-only --directory ss128-units --radius 16384 --b-max 16384 --large-primes 0 --rows 20000 --seconds 90
./ecdlp.exe sieve collect-relations --directory ss128-units --seconds 90
./ecdlp.exe sieve unit-class --relations ss128-units --out ss128-unit-class.json --seconds 300
./ecdlp.exe sieve verify-unit-class ss128-unit-class.json
python scripts/audit_unit_class.py ss128-unit-class.json
```

Here `ss128-base.json` is the verified SS-128 factor base with bound 100,000, constructed with the commands above. The first collection finished all 536,887,296 grid positions and retained 9,128 fully smooth quadratic rows. Its unit system had 8,808 equations, 9,128 variables and 89,936 supplied terms. Native affine CG found a 7,002-term word; exact native replay and the independent Python auditor verified its complete divisor, nonzero normalized map, conservative class-number bound and actual field image. The 4,549,797-byte self-contained witness is packaged as `fixtures/sieve-unit-class-ss128.json`. See [the validation record](validation-unit-class-ss128.json). The large witness runs were bounded component checks with other verification work active; their isolated end-to-end runtime was not measured. A separate isolated same-binary comparison on a 33,558,528-position grid retained 58 two-sided rows in 5.77 seconds and 1,166 quadratic-only rows in 4.77 seconds. This is one local collection pair, measuring unit-source yield rather than complete NFS throughput or an external speedup.

Quadratic-only journals have distinct method identifiers, empty quartic factor/map arrays and the same checksummed, resumable frame format. Exact quadratic norm factors, ordinary ideal roots, denominator valuations and maps are verified before publication and replayed on load. Bounded large-prime plans also work in this mode. The logarithm-equation builder **rejects quadratic-only source journals**, because they do not certify quartic divisors. A unit witness made from them can nevertheless normalize equations from a separate, fully verified two-sided journal.

A real SS-128 two-sided sample of 58 rows now builds and independently verifies 29 equations with 266 columns using this unit witness. This matrix is too small to certify the complete ideal-log set. SS-128 unit normalization is established; scalable two-sided collection, full-rank reconstruction, recursive descent and complete NFS performance remain unfinished.

### Quadratic-only special-q collection

Quadratic-only collection can also target an ordinary ideal on the quadratic side. The saved lattice and every accepted row are verified as in two-sided special-q collection, while the quartic norm is not factored. A special-q ideal above the factor base requires a large-prime allowance containing that prime. Quartic-side special-q is rejected for this mode.

```powershell
./ecdlp.exe sieve collect-relations --factor-base selected-base.json --quadratic-only --directory unit-q --special-q-side quadratic --special-q 111347 --special-q-root 22955 --radius 256 --b-max 256 --large-primes 2 --large-prime-bound 10000000000
./ecdlp.exe sieve collect-relations --directory unit-q --seconds 600
python scripts/audit_relations.py unit-q

./ecdlp.exe sieve collect-batch --directory unit-q-batch --factor-base selected-base.json --quadratic-only --generate-q --q-min 100001 --q-max 200000 --side quadratic --jobs 256 --share-base --radius 512 --b-max 512 --physical-bound 1000000 --large-primes 2 --large-prime-bound 10000000000 --workers 16 --seconds 600
./ecdlp.exe sieve batch-status unit-q-batch
python scripts/audit_q_selection.py unit-q-batch --q-min 100001 --q-max 200000 --jobs 256
```

For parallel processing of one ordinary quadratic-only grid, `collect-batch --grid --quadratic-only` partitions complete row bands; `scripts/audit_grid_batch.py` checks the partition and each supplied row. Resume either batch using only its directory and execution-budget options. Batch children retain their own complete mathematical manifests, including the special-q ideal and exact physical coordinates. Frobenius job suppression is not enabled for quadratic-only batches. `unit-class` currently accepts one journal, **not a combined batch**; these batches supply verified relation data but cannot yet certify a multi-source unit class. The [SS-192 quadratic special-q validation](validation/ss192-quadratic-special-q-2026-12-22/README.md) records completed campaigns and their raw connectivity limits. No curve solve or complete NFS system is claimed.

### Unit witness for the selected SS-128 field

The [selected alternative polynomial](#search-and-rank-alternative-conjugation-pairs) now has its own ordinary full-divisor witness. A native quadratic-only collection covers 536,887,296 positions and retains 10,910 rows. Its affine system has 9,026 equations and 10,910 variables; verified conjugate gradients produce a 9,296-term word. Native and independent Python replay check the complete denominator/ideal divisor, normalized nonzero map, class-number bound and actual finite-field image. The 6,204,477-byte self-contained certificate is packaged separately from the original field's witness:

```powershell
./ecdlp.exe sieve verify-unit-class fixtures/sieve-unit-class-ss128-selected.json
python scripts/audit_unit_class.py fixtures/sieve-unit-class-ss128-selected.json
```

Using the same small two-sided grid and bounds, the original and selected fields provide 131 of 9,539 and 272 of 9,596 independent base constraints respectively, after eliminating auxiliary large-prime columns. Their bases differ; these constraints cannot be added together. A larger selected-field grid has 45,446 audited rows and a 1,141-equation core. It supplies 849 base constraints, leaving 8,747 missing. No full-column-rank field-log bundle or SS-128 curve answer has been constructed.

A same-field three-factor pilot adds valid rows, increasing 11,728 to 13,976, but its retained coefficient system is byte-identical to the two-factor control: 291 equations and 272 base constraints. The third-factor collection takes 148 seconds in this observation. The two-factor default remains in place, and no larger three-factor campaign was launched. [The validation record](validation-selected-field.json) includes input/artifact hashes, exact rank diagnostics, all width timings, cross-binary resume checks and scope limits.

A [December 14 bounded selected-field pilot](validation-ss128-grid-qpilot-2026-12-14.json) tested another collection geometry. A 64-band physical grid supplied 23,806 replay-verified raw rows; filtering retained 349 equations and 313 independent protected-base constraints. Adding 512 generated quadratic special-q jobs supplied 2,195 more verified rows. The combined system passed native verification and independent Python replay; it retained 429 equations, 83 independent auxiliary columns and 346 independent protected-base constraints. Against the selected base's 9,596 target columns, the exact diagnostic still reports a 9,250-column deficit. The special-q addition gained 33 protected constraints, so this small geometry does not justify a full-rank campaign by itself. These are component diagnostics, not complete signed curve solves or solve-time benchmarks.

A [wider quadratic special-q pilot](validation-ss128-qwide-2026-12-14.json) reused the selected base and the 64-band grid, with the same 512 special-q jobs but radius 512 and `b-max` 2,048. It produced 7,398 verified rows and raised independent protected constraints from 346 to 462. Adding the already collected 512-job quartic batch raised them to 486, leaving 9,110 of 9,596 target columns unconstrained. Scaling the wide quadratic batch to 2,048 jobs produced 28,196 verified rows and 1,615 independent protected constraints with the grid, leaving 7,981 target columns unconstrained. At the native maximum of 4,096 jobs, 52,814 verified rows plus the grid yielded 30,509 filtered equations; exact auxiliary rank is 21,982, so even full row rank would constrain at most 8,527 of the 9,596 target columns. At least 1,069 remain unconstrained. The 4,096-job full-rank diagnostic exceeded its default pivot-entry budget; this last figure is a rigorous upper bound, not an achieved protected rank. Native verification and independent Python equation replay passed for all these systems. A separate earlier grid on the same selected polynomial reached 849 constraints; separately filtered ranks cannot be added. These are relation-rank diagnostics, not signed curve solves or solve-time benchmarks.

For a large verified system, `scripts/diagnose_log_rank.py --upper-bound-only` computes exact auxiliary rank without the expensive full elimination. It reports at most `min(observed protected columns, analyzed rows − auxiliary rank)` independent protected constraints. The reported deficit applies to the entire filtered system only when `complete_input` is true; the bound cannot establish the achieved rank or a completed logarithm solve.

A [three-batch large-core validation](validation-ss128-large-core-2026-12-14.json) then combined disjoint quadratic special-q intervals with the same physical grid. Two 4,096-job batches retained 73,626 equations and 1,136,112 matrix entries; adding a third retained 105,089 equations and 1,626,988 entries. The previous one-million-term portable limit rejected both combinations. With the bounded larger logarithm artifacts, both systems passed native replay and independent Python equation audits. The two-batch system also has a replayed full-column-rank certificate for all 52,067 columns, with 21,175 exact filtering pivots and a 30,892-column core. Its native affine solution passed both native and independent Python residual checks against every original equation; `scripts/audit_log_solution.py` also rejects a changed vector entry. A native-replayed bundle certifies 52,066 virtual ideal logs. A bounded smooth-lift search using that bundle [solved the signed December 14 SS-128 target](benchmarks/ss128-nfs-2026-12-14/audited-result.json), independently verified the proof and received site acceptance as #3314. The field-log bundle still reports `complete_nfs:false`: general individual descent remains incomplete, and one successful target does not measure its throughput.

### What the unit certificate proves

The witness is a product W of verified relation elements, with exponents reduced modulo ell. It checks **every ordinary quadratic ideal separately**, plus the nonmonic denominator J; conjugate ideals must not be folded here. All divisor exponents must be divisible by ell, while the second full Schirokauer coordinate must equal one. The existing conservative class-number bound establishes coprimality to ell. Thus `(W)=I^ell` implies I is principal, so `W=u*V^ell` for a unit u. Schirokauer maps kill ell-th powers, and the nonzero coordinate proves full rank on this rank-one unit group. This implication uses the class-number and local-unit framework described in [Barbulescu's thesis, section 6.4](https://docnum.univ-lorraine.fr/public/DDOC_T_2013_0183_BARBULESCU.pdf); the verifier checks the hypotheses rather than assuming map rank.

The certificate contains the retained relation snapshot, nonzero word exponents, full quadratic map and actual finite-field image of W. **W need not itself have norm +1 or -1**, and its field image is not claimed to be the image of an explicit global fundamental unit. Its ell-primary projection agrees with the unit class. Both verifiers rebuild the relations, all divisor sums, maps, class-number bounds and field image. Native four-bit simultaneous exponentiation and independent Python repeated powers provide separate arithmetic checks. A real 352-term SS-36 witness also matches the independently certified Pell unit's projected image after map normalization; `fixtures/sieve-unit-class-ss36.json` records that witness.

Generation first tries incremental sparse divisor elimination with a reconstruction DAG, stopping at the first nonzero unit-map dependency. Per-row fill is capped at 4,096 entries and retained divisor/trace terms at one million. Exhaustion of this route falls back to a verified affine solve, with optional `--filter`. Wide affine systems now use `A*D*A^T` in the smaller row space and recover `x=D*A^T*y`; tall systems keep `A^T*D*A`. Both routes check the original residual and retain the bounded Wiedemann fallback. These are scalar methods, not block or parallel NFS linear algebra.

On the saved larger SS-36 collection, native generation visited 2,699 rows, retained 2,698 pivots and 123,887 divisor/trace terms, and produced the 352-term reference word in 5.45 seconds including journal replay and verification. A separate single-pair comparison on a synthetic full-row-rank SS-128 scalar-field matrix (256 equations, 65,536 variables, 130,816 supplied terms) reduced computation time from 1.308 to 0.962 seconds with the smaller-space CG route. Both vectors passed independent Python residual checks. These are local development measurements, not an external-reference benchmark or a complete NFS throughput claim.

`--max-relations` selects an initial prefix of saved rows (default/max 100,000); initial journal replay still validates the saved collection. `--attempts` (default 8, range 1–64) and `--seed` (default 42) control the affine fallback. `--seconds` defaults to 600 (range 1–86,400) and is cooperative around parsing/source verification. There are no computation checkpoints. Existing outputs are refused, and a disk failure can leave an incomplete file that does not verify. Certificates use compact JSON and have a 64 MiB limit. An unsuccessful search proves neither absence of units nor rank deficiency.

The logarithm-equation builder accepts either this certificate or the earlier Pell certificate through `--unit-maps`. The chosen witness is embedded in the context and replayed during verification, field-log certification and target recovery. Relation witnesses use the actual image of W without imposing a literal norm-one-unit condition. The independent auditors support both formats; legacy Pell contexts retain their serialization and normalization. A real SS-36 bundle has been rebuilt and certified with the relation witness, with its ideal logarithms unchanged after the invertible change of unit coordinate. The separate SS-128 fixture below establishes that curve's quadratic unit projection. Neither fixture establishes a complete NFS/TNFS route or state-of-the-art performance.

## Certified virtual ideal logarithms

The client can now combine the verified equations, full-rank proof and affine solution into a self-contained directory of certified virtual ideal logarithms. It requires complete unit witnesses. The SS-128 relation-derived witness now satisfies the unit prerequisite, but a full-rank SS-128 ideal-log bundle has not yet been constructed; an unfinished Pell prefix remains insufficient.

```powershell
./ecdlp.exe sieve certify-field-logs --directory ss36-log-system --solution affine-model.json --rank rank.json --out ss36-field-logs
./ecdlp.exe sieve verify-field-logs ss36-field-logs
python scripts/audit_field_logs.py ss36-field-logs
```

The certification command rebuilds every saved relation and equation, independently checks the affine residual, and fully replays the rank proof. It does not trust a boolean or reported iteration count from another program. Rank plus consistency makes this vector the unique solution of the verified unit-corrected equations. The class-number, unit-rank and Frobenius conditions checked during setup identify it with the virtual ideal logarithms for the exact columns in `log-context.json`. These are logarithms attached to ideals with unit corrections, rather than logarithms of rational prime integers or elliptic-curve points. Missing ideals are not silently assigned zero.

Write `psi` for the ell-primary field logarithm normalized by `psi(G)=1`. On the quartic side an element obeys `psi(gamma)=sum(e*L_f)+lambda_f(gamma)/8`. The quadratic side additionally accounts for the denominator ideal, as in the equation construction above. The artifact stores one value per original column, the quartic unit logarithm `1/8`, and the reconstructed quadratic unit logarithm. Values retain the signed Frobenius-orbit convention used in the equation bundle.

An additional exact check evaluates the compact quadratic unit witness in the actual finite field. The continued fraction is replayed modulo the characteristic p to obtain that image U; its saved residues modulo ell squared cannot substitute for this replay. With `h=(p^2-1)/ell`, the command checks `G^(h*kappa_g)=U^h` and the unit's norm sign. This check does not expand the enormous integer unit or run a discrete-log search. Native tests compare both supported unit images with independent Python residues, including norm signs +1 and -1, and reject a unique but incorrect unit-log coordinate.

The output contains `source.json`, `system.json`, `log-context.json`, `solution.json`, `rank.json` and `field-logs.json`. The last file binds the canonical source/context, residual and rank witnesses, normalization, values and actual unit image; it is published last. The equation context is preserved with its original flags. The combined artifact reports `factor_base_logs_certified:true` and `complete_nfs:false`. Verification needs only these six files and performs all mathematical checks again. The Python auditor independently rebuilds the equations, rank recurrence, original residuals, hashes and unit image; a large audit can take much longer than native verification.

Each input/output file is limited to 64 MiB, with the existing snapshot and matrix bounds. An existing output directory is refused. Validation happens before creating it; a disk failure during output can leave a partial directory, which does not verify as a complete bundle. Preserve that directory for inspection and choose a fresh output for a retry. `--seconds` defaults to 600, with the same 1–86,400 range as rank replay. Parsing, bounded source/unit-witness verification and final synchronization can extend wall time; deadline/cancellation checks surround stages and run within sparse rank replay. Computation checkpoints are not implemented for this command.

This is logarithm reconstruction for the stored ideal set. The bounded individual and curve searches below use these values. General descent, scalable SS-128 two-sided collection and a complete optimized NFS/TNFS route remain outstanding.

## Certified relation-graph descent

After a field-log bundle has been certified, new special-q relations can extend its known ideal set without solving another global matrix. The client subtracts the known logarithms from each equation. An equation with exactly one unknown determines that logarithm uniquely; its value can then unlock other equations. When this peeling process stalls, bounded local elimination can recover logs from a connected component. A component need not have full rank: a particular ideal log is certified if its reduced equation has no dependence on any free variable. The other logs remain unresolved.

```powershell
./ecdlp.exe sieve extend-field-logs --logs ss36-field-logs --relations q-job-1 q-job-2 --out extension.json --seconds 600
./ecdlp.exe sieve verify-log-extension --logs ss36-field-logs --certificate extension.json --seconds 600
python scripts/audit_log_extension.py --logs ss36-field-logs --certificate extension.json
```

Portable `source.json` snapshots can replace or supplement journals using `--snapshots source-1.json source-2.json`. These have the same self-contained manifest/row structure as an exported logarithm-system source. Every row is checked again; the original journal directories are unnecessary. A snapshot certifies its mathematical rows, not collector effort or complete grid coverage. Journal inputs precede snapshot inputs in the embedded source array.

For a larger special-q campaign, pass its stopped batch directory and the last certified extension directly:

```powershell
./ecdlp.exe sieve extend-field-logs --logs ss128-field-logs --previous-extension earlier-extension.json --batch target-q-batch --coalesce-sources --out next-extension.json --seconds 3600 --threads 22
```

This replays the earlier certificate, checks every present batch child against its saved plan, and verifies each row before grouping duplicate physical positions. It then reconstructs and checks the resulting equations and refuses any value that disagrees with the earlier extension. Original journals remain untouched; the output is a new, self-contained certificate. `--coalesce-sources` also accepts ordinary `--relations` and portable `--snapshots` inputs, including compact shared-factor-base source bundles. Each input remains subject to its own format checks. Normal derivation and the final certificate retain the 64-source, 100,000-row, one-million-term and 64 MiB limits. Coalescing can fit many small jobs under those limits but does not waive them.

To keep unresolved equations from a large earlier certificate while adding another batch, use `--compact-output` with the same command. This option bounds the verified in-memory derivation at 128 MiB, two million terms and 100,000 rows. Before publication it selects only implication and block-pivot witness rows, rederives the result, requires the exact same certified log map, and checks the ordinary one-million-term and 64 MiB certificate limits. A budget failure creates no successful output. The earlier certificate and relation journals remain intact. The separate `compact-log-extension` command below remains useful when an already published certificate contains unused rows.

For an extension that has accumulated many unused relation rows, compact its witness before the next batch:

```powershell
./ecdlp.exe sieve compact-log-extension --logs ss128-field-logs --certificate next-extension.json --out compact-extension.json --seconds 3600 --threads 22
./ecdlp.exe sieve verify-log-extension --logs ss128-field-logs --certificate compact-extension.json --seconds 3600 --threads 22
python scripts/audit_log_extension.py --logs ss128-field-logs --certificate compact-extension.json
```

Compaction fully replays the input certificate, retaining physical rows cited by successful implication steps and local-block pivots. The original replay checks every equation, including redundant rows, before any are removed. The retained pivot rows uniquely determine each block's certified values; the command rederives the extension and requires the exact same certified ideal-log map and count. It writes a separate self-contained certificate without changing the original or the base bundle. The final output can be passed as `--previous-extension`. The new certificate may organize the same logs into a different mix of implication steps and local blocks. Every retained row is checked again during verification; compaction does not certify a new ideal log or make a deficient relation system full rank.

Native creation and verification replay the base bundle's source equations, rank proof, residual and actual unit normalization. Every supplied journal is locked and snapshotted, every row is checked, and the original normalized equations are rebuilt. Exact cross-source equation deduplication avoids counting overlaps twice; hashes only locate comparison candidates, and equality is checked on the actual terms and right-hand side. The queue processes dependencies as they become available and checks fully known equations for contradictions.

The extension embeds the relation snapshots and a replayable implication trace, bound to the exact canonical base record and polynomial. It contains no replacement unit normalization or assumed logs. A changed dependency, source, value or base is rejected. Verification still needs the original six-file base bundle, but does not need the original journal directories. Empty progress, interruption and exhaustion do not publish a successful extension. Existing outputs are refused; to incorporate later work, use a fresh output and either the combined journals or `--previous-extension` with coalescing.

After peeling, unknown ideals are partitioned by their shared equations. Components with at most **128 unknowns** are eligible for local exact Gaussian elimination. Full-rank blocks determine every component log. For a rank-deficient component, reduced pivot rows determine only coordinates with zero coefficients on all free columns. The native solver also constructs a complete affine solution by setting free coordinates to zero and checks **every original component equation**, including rows outside the selected pivot basis. A proof records the original pivot-equation references, certified columns and logarithms. Native replay reconstructs the deterministic elimination; the Python auditor independently row-reduces the selected equations and checks the claimed coordinates and residuals. Oversized components remain unresolved. A size limit is not a rank-deficiency claim. Contradictions found during elimination or residual checks abort publication.

Extensions consisting only of peeling retain schema `ecdlp-participant/sieve-log-extension/v1` and the same replay semantics. Extensions containing only full-rank blocks use `/v2`. A partial-rank block uses `/v3` and carries an explicit `partial` marker. New certificates use compact JSON so a verified relation set is not rejected solely because indentation exceeds the unchanged 64 MiB certificate limit; older pretty-printed certificates still replay. Older v1/v2 certificates replay under their original algorithms, without silently adding newly discoverable partial-rank results.

The compact writer published a 35.8 MB SS-128 extension from a previously completed 4,096-job batch after the pretty-printed certificate exceeded 64 MiB. Native replay and an independent implication audit certified 10,611 additional ideal logs. [Four paired original signed target solves](benchmarks/ss128-qthird-extension-2026-12-23/README.md) measured the resulting CPU search; the extension was faster on three dates and slightly slower on one. The certificate is bound to one base log record and polynomial, not a general NFS completion.

Without coalescing, limits are 64 source journals, 100,000 supplied rows, one million supplied terms and a 64 MiB source/certificate budget. With coalescing, more input jobs may be combined, but the input row/term limits and the final 64-source/64 MiB certificate limits still apply. The cooperative time budget covers base replay and inference; parsing, an individual operation and final writes can extend wall time. This stage has no inference checkpoint.

The independent Python auditor normally repeats the complete base rank audit too. For a base whose full audit was completed earlier, `--trusted-base-record HASH` can pin its retained canonical record hash: all base equations, residuals and bindings are still checked, but the rank recurrence is not repeated. That mode assumes the earlier complete audit and reports `base_rank_replayed:false`; taking a hash from an unverified certificate does not establish the base's validity.

Pass `--log-extension extension.json` to `field-target`, `curve-target`, or normal `solve --field-logs ...` to load the new values after replay. Quartic ideal additions become available to the existing lift search; all final field exponentiation, original-curve multiplication and participant-proof checks remain mandatory. To certify a specific already chosen lift `a+b*alpha` directly:

```powershell
./ecdlp.exe sieve field-lift --logs ss36-field-logs --log-extension extension.json --coefficients=-123,456 --out lift.json
./ecdlp.exe sieve verify-field-target lift.json
python scripts/audit_field_target.py lift.json
```

Both decimal coefficients must have magnitude at most one million. This command performs no random target search and fails if the lift still contains an unknown/nonordinary ideal. Its compact result is checked by exact finite-field exponentiation and can be verified without either precomputation or extension.

`extend-field-logs` performs relation-driven descent over supplied work. The development command below can also discover bounded ordinary-ideal children. Larger components still need sparse/block linear algebra; complete recursive field-target descent, full-rank SS-128 logarithms and the BN/BLS tower routes remain unfinished.

The [real SS-36 validation](validation-log-extension.json) starts from the previously independently audited 9,545-ideal basis. Two new jobs yielded 12 and 18 rows; deliberately supplying one journal twice exercised cross-source deduplication. Replay derived 28 new ideal logs, 26 depending on earlier derived values, and discarded 12 duplicate equations. Lift `1123+3011*alpha` failed with the original basis, then recovered logarithm `bfb8b93bc` with the extension and passed independent finite-field exponentiation. A changed step value failed both native and independent verification. Normal offline participation also produced a verified historical proof. Native commands repeated full base rank verification; the Python extension audit pinned the exact earlier-audited base, whose six file hashes were rechecked. This validates a supplied graph, not a complete target-descent strategy or an external performance comparison.

A separate [cyclic-component validation](validation-log-cycles.json) uses two independently constructed SS-36 rows with two unknown ideal logs and no single-unknown implication. The reduced coefficient matrix is `[-1,-1; -1,1]` modulo the subgroup order, with determinant `-2`. Native elimination and independent rank/residual checks recover both values. Lift `-735748+409987*alpha`, unavailable with the base alone, then yields logarithm `cf767778` and passes independent finite-field exponentiation. Both verifiers reject a repeated pivot reference, and native replay still accepts the prior v1 extension. These portable rows certify exact mathematics; their independent CRT construction does not attest native collector throughput or grid coverage. Native commands replay full base rank; the independent block audit pins the exact previously audited base.

## Automatic ordinary-ideal descent

Development builds after v0.6.0 include `descend-ideal`. An ideal is identified by its polynomial side, rational prime and root. Given one unknown ordinary ideal and a certified logarithm bundle, this command collects special-q relations for that ideal. If a relation contains other unknown ideals, it tries to resolve those first. Every unknown child must have a strictly smaller rational prime than its parent; known logarithms may have any prime. Units and exceptional ideals must already be known. This bounded strategy can miss valid descent paths.

```powershell
./ecdlp.exe sieve descend-ideal --logs ss36-field-logs --factor-base ss36-base.json --directory ideal-descent --side quadratic --prime 306464819 --root 11404705 --radius 32 --b-max 64 --large-prime-bound 1000000000 --large-primes 3 --cofactor-work 20000 --max-nodes 64 --max-depth 12 --rows-per-node 64 --seconds 600
```

The example target is from the SS-36 validation; it requires a compatible certified basis. The factor base must contain complete verified ordinary roots for the same polynomial. `--side quartic` selects the other side. Primes are bounded by `10^12`, and roots must be nonzero, below their prime and valid for the chosen polynomial. The command canonicalizes the conjugate orbit before saving the plan. An ideal already in the certified basis is refused.

The saved `plan.json` binds the base record, polynomial, collection geometry and resource limits. `nodes.json` records registered child identities before their directories are created. Each child has its own locked, mathematically checked journal under `jobs/`. Restart with only the base path, saved directory and a new time budget:

```powershell
./ecdlp.exe sieve descend-ideal --logs ss36-field-logs --directory ideal-descent --seconds 600
```

Creation options, including node/depth/row limits, are immutable on resume. Use a fresh directory to change the strategy or raise those limits. Defaults are radius 32, `b-max` 64, three large primes per side, cofactor work 100,000, 32 registered nodes, depth eight and 64 accepted rows per node. The default large-prime bound is the square of the active factor-base bound, capped at `10^12` and below the subgroup order. Hard caps are 64 nodes, depth 32 and 4,096 rows per node; unsuccessful branches consume the node budget too. Each child journal is limited to eight MiB. The time budget includes base replay and is cooperative; parsing, individual operations and durable writes can extend wall time.

On interruption or exhaustion, keep the directory: saved rows and cursors are rechecked and reused. A torn final journal write can be repaired; complete checksum or mathematical corruption is rejected. Conflicting creation options, mismatched plan bindings, changed child manifests, unregistered jobs and conflicting processes are refused. Relocating the entire directory is supported. A bounded miss returns a failure and does not publish an extension; resuming does not increase an exhausted immutable resource cap.

Success publishes `extension.json` only after a separate derivation from the fully replayed base and selected relations reproduces the target value. The export coalesces checked rows to avoid repeating the factor base for each node, then verifies the rewritten witnesses. It uses the existing v1 extension format and can be independently audited or loaded with `--log-extension` by the commands above. Original child journals retain the collection provenance. A completed resume verifies the saved extension again without replacing it.

The standalone command resolves one requested ordinary ideal. The shared workspace below also dispatches unknown factors from field-target lifts automatically. Nondecreasing/cyclic search strategies, unknown exceptional ideals and full-rank large-field precomputation remain unfinished; both routes still report `complete_nfs:false`.

The [SS-36 validation](validation-recursive-descent.json) discovers 21 new ideal logs across 22 registered jobs, with dependency depth seven, from the previously audited 9,545-ideal basis. The requested logarithm matches an earlier result that was not supplied to the search. Lift `4399+5807*alpha` fails with the base alone, then recovers `9d1eccd2e` with the new extension and passes independent finite-field exponentiation. The compact result is shipped as `fixtures/sieve-recursive-lift-ss36.json`; `sieve verify-field-target` and `scripts/audit_field_target.py` can verify it without the precomputation. The small recursive search fixture explicitly assumes its frontier values and is not a replacement certified database.

### Use recursive descent from a field or curve target

Prepare a reusable workspace once, using the same fully certified base and polynomial as the target search:

```powershell
./ecdlp.exe sieve prepare-descent --logs ss36-field-logs --factor-base ss36-base.json --directory target-descent --large-prime-bound 1000000000 --cofactor-work 20000
./ecdlp.exe sieve field-lift --logs ss36-field-logs --descent-directory target-descent --coefficients=92992,72097 --out lift.json
./ecdlp.exe sieve field-target --logs ss36-field-logs --descent-directory target-descent --element 3735aae0ed,3e64571779 --out individual.json --seconds 600
```

`field-target` first forms short subfield-scaled lifts of shifted targets. It also tries degree-three quartic lifts after projecting each target to the order-ell subgroup. With `--descent-directory`, the subfield-scaled route factors unresolved norms using the native cofactor engine (both sides in development builds), checks the resulting prime/root ideals and asks the shared forest to resolve missing logs. It tries larger unknown factors first. A failed root can leave useful checked children for later trials. Every newly used log must be reproduced by a separate extension derivation before the final lift is evaluated. The quartic route now lets one best-norm lift per shift use the same forest for ordinary quartic ideals; other candidates use already certified logs. Exact finite-field exponentiation still verifies the target answer.

The same `--descent-directory` option works with `sieve curve-target`. Normal participation selects the shared route with `--sieve-descent`:

```powershell
./ecdlp.exe solve --curve ss-36 --handle YOUR_HANDLE --field-logs ss36-field-logs --sieve-descent target-descent --max-seconds 600
```

This remains opt-in. It uses one verified base runtime for both curve pairing images and checks the recovered scalar in the original curve before creating a participant proof. Without a descent workspace, the search uses only the supplied certified logarithms. `--log-extension` remains available for already certified additions.

The workspace saves an immutable `forest.json`, a shared `nodes.json` roster and independently resumable child journals. One consumer holds its OS lock across a search; all field targets using this exact basis share the same node budget and checked cache. Defaults are 64 total registered jobs, depth 12, 64 accepted rows per job, radius 32, `b-max` 64, three large primes per side and cofactor work 100,000. Preparation accepts the corresponding tuning flags. The shared forest can be provisioned for up to 1,024 jobs; the standalone command retains its 64-job cap. Each child journal is bounded to eight MiB, so larger forests need correspondingly more disk. The large-prime bound defaults to the squared active base bound, capped at `10^12` and below the subgroup order. Unsuccessful branches also consume jobs, and a fresh workspace is required to change this immutable policy.

For a fully certified basis where recursive descent is not wanted, prepare the workspace with `--max-nodes 0`. It still verifies the basis, locks the shared workspace, and saves independently checked field answers, including the fixed curve generator. No descent jobs can be registered. Large-field shifts retain the closed-roster parallel search instead of waiting for a job slot to fill. This option does not make incomplete factor-base logs complete.

The parallel quartic search screens up to 16 candidate norms from one shift together. Let `P` be the squarefree product of primes with certified logs and `N` the product of those candidate norms. One `gcd(P, N)` finds every allowed prime needed by any candidate; `gcd(norm, gcd(P, N))` selects the factors for one candidate, and repeated exact division removes their powers. This gives the same cofactor as separate screens while dividing the large prime product only once per shift. The search still checks every selected lift against the exact field equation and verifies a recovered scalar on the original curve.

A full job budget does not end the target search. It can still resolve registered ideals and try lifts over cached logs. Development builds divide registered primes from either number-field side before cofactorization. For quartic lifts, a squarefree product of all base and registered quartic primes screens out impossible norms before attempting expensive cofactorization once the roster is full. An unregistered exceptional factor outside the supplied base can therefore reject a lift even if its anti-invariant contribution would be zero.

Successful new knowledge is atomically published to cumulative `extension.json`. Reopening replays that certificate; journals are mathematically checked when reused for further work. A failed or interrupted update requires reopening before its in-memory cache can be used again. A completed certificate survives a failed later publication. Initial cofactor attempts and the field-target trial cursor are not checkpointed: a restart repeats their deterministic trial sequence while reusing checked ideal logs and journal progress. The caller's cooperative time/cancellation budget includes the one full base replay, initial splitting and all recursive work.

#### Reuse completed field answers

The shared workspace also saves completed field logarithms automatically. Repeated `field-target` requests can use the exact saved answer regardless of search seed. `field-lift` saves its checked result too. Curve searches reserve a separate slot for the fixed generator's pairing image, so later targets do not have to recover that logarithm again. Both curve pairing images still undergo field verification, and the final scalar is checked on the original curve. A cache hit reports zero search trials.

The `field-results/` directory contains at most 64 ordinary answer proofs, one reserved `generator.json` proof and one `.pending` temporary file. Each file is limited to 64 KiB. At capacity, a new ordinary answer replaces the oldest ordinary file by modification time; the reserved generator is never evicted. Reads do not change this age. Rotation removes the old entry before publishing the new one to preserve the bound even after interruption; the evicted answer may need recomputing if publication fails.

Filenames locate candidates. Before using an answer, the client compares the complete polynomial and exact input coordinates and repeats the finite-field exponentiation check. Wrong keys, different polynomials, changed logarithms, malformed files and invalid cache structure are refused. Cache proofs retain the standalone field-result schema and can be audited without the large precomputation. After a curve search has saved its generator result:

```powershell
./ecdlp.exe sieve verify-field-target target-descent/field-results/generator.json
python scripts/audit_field_target.py target-descent/field-results/generator.json
```

A completed answer is synchronized and atomically renamed before the outer field/curve/participant proof is published. If the process exits before that outer proof is saved, a retry can reuse completed answers. A partial `.pending` file is never an answer and is replaced during a later publication. Existing workspaces gain this directory lazily; their plan, journal and extension formats are unchanged.

Each invocation still fully revalidates the supplied precomputation before opening the answer cache. Zero search trials therefore do not mean zero startup cost. In-progress trials/cofactor attempts and resident precomputation reuse remain separate outstanding work.

Initial cofactor arithmetic supports up to eight native words, or 512 bits in the Windows/Linux x64 builds, and returns only deterministically proved 64-bit prime factors. Prime/root and geometric limits can still reject a candidate. This internal path does not widen the existing 256-bit standalone `cofactor` certificate format. Arbitrary-width descent, broader search strategies, full-rank SS-128/192/256 precomputation and the MNT/BN/BLS tower routes remain outstanding. No state-of-the-art complete-solve performance follows from this integration.

The [integration validation](validation-field-descent.json) covers a cold SS-36 target, original-curve recovery, a historical participant proof, relocation and forced-exit/torn-journal recovery. It also records a short attempt that exhausted its job budget before a successful resume with the normal trial budget. The standalone lift proof `fixtures/sieve-recursive-target-lift-ss36.json` verifies logarithm `e4dc9453e` for the chosen lift `92992+72097*alpha`, without needing the large precomputation to check the answer.

## Individual field logarithms

Once a verified field-log bundle exists, the client can try to recover an individual target logarithm. A field element has two hexadecimal coordinates: `real,imaginary` represents `real + imaginary*i`, where `i^2=-1`. Coordinates must be canonical lowercase hex, smaller than the field characteristic. Zero has no multiplicative logarithm.

```powershell
./ecdlp.exe sieve field-target --logs ss36-field-logs --element 3735aae0ed,3e64571779 --out individual.json --trials 100000 --seconds 600
./ecdlp.exe sieve verify-field-target individual.json
python scripts/audit_field_target.py individual.json
```

The result is the ell-primary logarithm `psi(z)`, normalized by the same `psi(G)=1` as the bundle. It satisfies `G^(h*psi(z))=z^h`, where `h=(p^2-1)/ell`. Rational factors and other cofactor torsion disappear under this projection. The returned value is not generally the elliptic-curve private scalar. The curve command below handles that additional reduction and verification.

The search first revalidates the entire six-file bundle, including rank, residuals and actual unit normalization. It multiplies the target by known powers of G and takes a short lattice lift up to a rational factor. A fully known factorization yields the logarithm after its Schirokauer unit correction and shift are removed. By default, a missing ideal or unresolved factor rejects that candidate. The optional shared workspace above can resolve bounded missing ideals recursively. Every answer is checked by exact finite-field exponentiation before publication. Either bounded strategy can exhaust its budget even when a logarithm exists.

Development builds after v0.6.0 try **both number-field sides**. For a primitive lift `a+b*alpha`, the quartic norm is `a^4+b^4`; the quadratic norm is `|v*a^2-u*a*b-v*b^2|` for `g(x)=v*x^2+u*x-v`. The search tries the smaller norm by bit length first, then the other side. It checks both known-log routes before spending recursive work on either one. Rational common factors and coefficient signs are normalized without changing the ell-primary field logarithm. This is a bounded two-sided splitting strategy, not a complete general descent or an implementation of every lattice optimization in [Guillevic's individual-log work](https://arxiv.org/abs/1505.07553).

Current development source also tries a four-coefficient lift `P(x)=a+b*x+c*x^2+d*x^3` in the quartic field. For a projected target `T` of norm one, it solves the exact congruence `P(alpha)=T*P(alpha)^p` as a rank-four integer lattice of index `p`, then reduces that lattice using exact rational LLL. The first reduced vector has quartic norm bounded in terms of `p` rather than the roughly `p^2` norm of the old two-coefficient lift. Each candidate's degree-four resultant, complete prime-power ideal valuations, Schirokauer correction and projected field power are checked before use. It enumerates a bounded set of short vectors per shift and counts each against `--trials`. With a recursive descent workspace, the best-norm quartic vector of each shift may factor through proved 64-bit primes and resolve missing ordinary ideals in the durable special-q forest. Candidates without a workspace still use certified known ideals only. The existing two-sided route also retains recursive descent. This remains an initial splitter with bounded descent, not yet a measured SS-128 solve or a complete general NFS descent.

With no recursive workspace and a characteristic of at least 128 bits, the Frobenius shift families can use the configured CPU workers. After one legacy two-sided trial, each worker receives disjoint shifts and the remaining `--trials` limit is shared atomically. The serial large-field route also limits that legacy attempt to the first shift, then spends its budget on quartic vectors. The first verified answer wins; workers finish their current bounded arithmetic before returning. Trial counts can vary with scheduling, while the returned logarithm is verified in the field. A recursive workspace uses serial search while its mutable forest can register new ideals. Once that roster is full, large-field search snapshots only certified ideal logs and assigns the remaining shifts to CPU workers. This closed-roster phase cannot discover another ideal log. Every returned logarithm still receives exact finite-field verification. No speedup or new completed-curve timing is claimed without an actual solve.

The closed-roster phase saves `shift-progress.json` in the locked descent workspace. Its per-worker cursors advance only after a whole Frobenius shift family has been screened, and are written atomically every 256 completed families and when the workers stop. Resume repeats at most the last incomplete family and any work since the last successful write; it never skips a partially checked family. The record binds the base certificate, field target, starting shift, arithmetic parameters and full certified log set. A changed target, seed or log extension starts a new search; a changed worker count requires at least the saved count, and the saved count remains the active stride. The per-invocation `--trials` cap still counts only that invocation. This is scheduling state, not a proof of an exhaustive search or a field logarithm.

The closed-roster parallel quartic search with a durable descent workspace can also retain a lift whose norm has exactly one missing ideal logarithm. Its known terms and signed ideal exponent give a linear equation for the target logarithm. Two lifts involving the same ideal with different signed coefficients eliminate that unknown; the candidate answer is accepted only after exact finite-field exponentiation. The optional new prime must be proved, split completely and at most one million; larger or multiply unresolved cofactors are skipped. Version 2 of the shift-progress record saves these partial equations alongside completed cursors and verifies their checksum on resume. A version 1 record is migrated without discarding its verified cursors, so newly recognized partials come only from shifts searched after migration. The bounded table and 32 MiB record cap prevent unbounded memory or disk growth. Searches without a durable workspace keep the known-ideal-only hot path. This widens the certified search path but does not establish a complete SS-128 solve or a performance gain.

The quadratic side uses the same signed ideal contributions and denominator correction as the certified relation equations: `psi(gamma)=sum(e*L)+kappa_g*(lambda_g(gamma)-lambda_g(alpha)/2)` modulo ell. It divides fixed exceptional factors even when their zero contribution has no matrix column. Leading, split-conductor and split-two factors use their exact local valuations and require their certified exceptional logarithms when the contribution is nonzero. Missing exceptional logs reject that route; ordinary recursive jobs cannot supply them. The native local rules accept wider target coefficients and valuations while retaining the existing 192-bit collection-journal limit. The independent Hensel oracle can be reproduced with `python scripts/generate_exceptional_target_vectors.py --check`. Existing field-result, curve-result, extension and cache formats remain unchanged.

The [two-sided validation record](validation-dual-side-descent.json) compares three SS-36 field targets against the same certified basis without a workspace or answer cache: baseline trial counts 295/2,513/1,643 become 295/68/151. A known curve target's two searches change from 502/1,843 to 112/283. All four compact proofs are byte-identical to the baseline and pass independent mathematical verification. The direct lift `29+alpha`, rejected by the quartic route, now recovers through the quadratic side. Independent checks of the 100 pinned quadratic test lifts are reproducible with `python scripts/audit_quadratic_targets.py`. Trial counts do not measure a universal speedup: the observed command times include rank replay and overlap other validation work. Full-rank large-field precomputation, more general splitting/descent and complete NFS/TNFS performance remain unfinished.

`--trials` defaults to 100,000 (range 1–1,000,000), `--seed` to 42, and `--seconds` to 600 (range 1–86,400, including bundle replay). Budgets are cooperative; parsing and unit-witness replay can extend wall time. Cancellation or exhaustion produces no proof. An existing output file is refused. There is no search checkpoint yet. The stderr trial count is diagnostic telemetry, not a mathematical certificate or exhaustive coverage claim.

The compact result certificate embeds the polynomial setup and verifies without the precomputation or search transcript. Its native and independent Python verifiers enforce a 64 KiB input limit and check exact field exponentiation. `fixtures/sieve-field-target-ss36.json` records a real recovered answer: the known target `G^123456789` gave `75bcd15` after 2,513 trials with seed 42 and the larger SS-36 precomputation described above. This is a scaled individual-log validation, with `complete_nfs:false`; it does not establish SS-128 feasibility or state-of-the-art throughput.

## Curve recovery and participant proofs

The client connects these field logarithms to actual SS curve points. Supply the affine target's canonical hexadecimal `x,y` coordinates and a certified precomputation for the same curve:

```powershell
./ecdlp.exe sieve curve-target --logs ss36-field-logs --target 18479effd9,26e8cabf6a --out curve-result.json --seconds 600
./ecdlp.exe sieve verify-curve-target curve-result.json
python scripts/audit_curve_target.py curve-result.json
```

The command checks subgroup membership, replays the precomputation once, computes reduced Tate pairings of both the standard curve generator P and target Q, and searches both field logarithms in that one verified runtime. If their logarithms are b and t, the recovered scalar is `d=t/b mod ell`. A zero generator logarithm is an error. Before saving anything, it checks both field powers and **dP=Q in the original curve**. Curve-result certificates contain the polynomial setup, target, both field logarithms and scalar. Their verifiers recompute the actual pairings and the curve equation without the large precomputation. The Python verifier uses ordinary affine integer arithmetic and retains all vertical Miller denominators, independently checking the native denominator-elimination route.

The trial cap and time budget have the same bounds as `field-target`. The trial cap applies to each of the two searches; the time budget covers the whole command. Seeds are `--seed` (default 42) and `seed+1` modulo 2^64. Existing outputs are refused. With a saturated recursive workspace, completed parallel shift families resume from its bound progress record; serial and unadorned searches still have no trial checkpoint. The 64 KiB result-file limit applies to both native and Python command-line verifiers. `fixtures/sieve-curve-target-ss36.json` is a real recovered example with scalar 123456789: the generator and target searches took 502 and 1,843 trials. Independent full-denominator pairing vectors for all three SS fields are in `fixtures/sieve-pairings.json`.

For a normal participant proof, use the explicit experimental `--field-logs` option on `solve`:

```powershell
./ecdlp.exe solve --curve ss-36 --handle YOUR_HANDLE --field-logs ss36-field-logs --max-seconds 600 --out proof.json
./ecdlp.exe verify proof.json
```

This verifies the day's signed beacon, derives its exact target, runs the same native recovery path, signs with the recovered scalar and verifies the standard participant proof before saving it. It does not submit automatically. `--field-logs` requires the default `--backend auto`, an SS curve and a budget of at most 86,400 seconds; it conflicts with rho checkpoints and distinguished-point settings. Optional `--sieve-trials` sets the per-pairing trial cap (default 100,000; maximum 10,000,000). The deterministic search seed is the daily round. Precomputation/target curve mismatches are rejected, and exhaustion does not silently fall back to rho. With `--field-logs`, `--threads` defaults to one and accepts 1–256 workers for supported algebra during precomputation replay. Large-field known-ideal Frobenius search uses CPU workers when no mutable forest is attached or after its job roster fills; recursive ideal work remains serial. Proof metadata records the configured maximum thread count, rather than measured utilization, and `total_ops:0`, because smooth-lift trials and finite-field/matrix operations are not a measured count of rho curve operations. Reported computation time includes precomputation replay. Daily-runner configuration does not yet select this experimental route.

The successful SS-36 fixture and participant path close the scaled pairing-to-scalar integration step. Special-q collection, supplied-relation extensions and bounded ordinary-ideal descent are described above. Full-scale individual descent, full-rank SS-128 ideal logs, BN/BLS tower attacks and complete state-of-the-art performance remain unfinished. `complete_nfs` and the catalog's `pairing_nfs` remain false. The existing `--backend mov` still denotes finite-field rho.

## Optional sparse filtering and reconstruction

Add `--filter` to remove degree-one, degree-two and bounded degree-three columns before the sparse search:

```powershell
./ecdlp.exe sieve linear --system fixtures/sieve-linear-ss128.json --mode solve --filter --out filtered-certificate.json
./ecdlp.exe sieve verify-linear --system fixtures/sieve-linear-ss128.json --certificate filtered-certificate.json
```

Column degree means the number of remaining equations that contain that variable, after repeated entries and modular cancellations have been combined. With a degree-one column, its equation can be saved for back substitution and removed. With a degree-two or degree-three column, one equation eliminates the variable from each other incident equation. The shorter pivot row is selected, with row index as a deterministic tie-breaker. For pivot coefficient `a` and other coefficient `b`, each retained equation becomes `a * other - b * pivot`; no division or integer truncation occurs during the merge. All replacements are checked before any row changes, so a skipped degree-three merge leaves the original equations intact. Merged coefficients use the full native modular width, even when they exceed the signed input coefficient range.

Every removed equation is retained in an in-memory reconstruction trace. After solving the core, back substitution recovers all original variables using one batched modular inversion for the pivot coefficients. Variables absent from the core are free: an inhomogeneous solve chooses zero for them; a homogeneous search can set one free variable to one to construct a nonzero kernel vector. Empty equations are removed only if their constant is zero. A nonzero constant in a zero row is rejected as inconsistent.

No equations are discarded to force a square core. A rectangular affine core uses the augmented kernel solve described below, then reconstruction checks every original equation. A fully eliminated homogeneous system without a free variable has a trivial kernel, so it produces no nonzero certificate. These exact elimination outcomes differ from randomized projection exhaustion, which still proves neither full rank nor inconsistency.

Filtering is opt-in. It can remove an entire sparse chain, but can also add setup cost or fill to a denser system. A degree-two or degree-three merge is skipped if any input or output row exceeds 4096 coefficients. The live nonzero budget is twice the original nonzero count; a candidate exceeding it stays in the core. Reconstruction history is capped at four million coefficient entries. Queue entries are deduplicated and bounded by the column count. These are structural bounds, not a byte-accurate RAM quota; filtering needs extra memory for mutable rows, column incidence and reconstruction. The final certificate still verifies every original equation.

The `Sparse filter:` JSON line on stderr reports original/core dimensions and nonzero counts, pivot counts, free variables, trace size, and whether the trace cap was reached. Whole-matrix application counts exclude individual filtering row operations; elapsed certificate time includes setup, filtering, search, reconstruction and independent verification, and excludes final output writing. No timing field proves a speedup on a real NFS relation matrix.

On one saved, certified SS-128 relation system with 56,150 equations, 52,107 columns and 812,052 nonzeros, the earlier degree-one/two filter left 37,759 core columns and 744,906 core nonzeros. The bounded degree-three filter left 29,990 core columns and 797,496 core nonzeros. Both runs hit a 60-second linear-solve limit without a certificate. This is a structural diagnostic: the smaller core also has more nonzeros, so it does not establish a faster completed solve.

Certificates retain their original schema and bind the **original** system. Native residual verification and independent BigUint verification both check the reconstructed full vector against every original equation. The independent verifier needs no filter trace and accepts certificates made with or without filtering. The trace is not yet checkpointed; interrupted computation has the same no-certificate behavior described below.

## Algorithm and failure behavior

Affine solves now first try exact finite-field conjugate gradients on `B=Aᵀ D A`, `c=Aᵀ D b`, with a reproducible random nonzero row diagonal `D`. This follows the sparse-system approach discussed by [LaMacchia and Odlyzko](https://www-users.cse.umn.edu/~odlyzko/doc/arch/sparse.linear.eqs.pdf). Each iteration applies `A` and its transpose without constructing the normal matrix, updates a constant number of vectors, and uses exact modular arithmetic. There is no real-number positivity assumption. A nonzero vector can have zero self-product in a finite field, a recurrence denominator can vanish, and normal equations can admit spurious solutions. Every such case either returns no candidate or must pass the original `A*x=b` residual before acceptance. A zero normal residual alone is insufficient.

With the default `--block-size 1`, one conjugate-gradient attempt uses at most the smaller normal-operator dimension in iterations. Breakdown or failure to verify falls back to Wiedemann; the failed attempt counts against the total `--attempts` budget, and both paths share the same deadline and cancellation flag. With that default, `--attempts 1` runs Wiedemann directly. An all-zero affine RHS returns the zero solution. Kernel searches continue to use Wiedemann. The certificate schema and independent BigUint checks are unchanged.

### Solve several directions in one sparse pass

An opt-in block solver processes several search directions together. It reuses each sparse coefficient across those directions, reducing repeated reads of the matrix. Choose a block size from 2 through 16 for an affine solve:

```powershell
./ecdlp.exe sieve linear --system system.json --out solution-block8.json --mode solve --filter --block-size 8 --seconds 600
./ecdlp.exe sieve verify-linear --system system.json --certificate solution-block8.json
```

The three-term conjugate-direction recurrence is based on the block Lanczos framework in [Eberly, *Reliable Krylov-Based Algorithms for Matrix Null Space and Rank*](https://pages.cpsc.ucalgary.ca/~eberly/Research/Papers/nullspace_and_rank.pdf). It applies `Aᵀ D A` for tall systems or `A D Aᵀ` for wide systems, without constructing either dense normal matrix. Several current and previous direction blocks are retained; working vector storage grows with the dimensions times the requested block size. Dense operations are confined to the small block Gram matrices. Symmetric products compute only one triangle, and sparse coefficients +1 and −1 use addition and subtraction directly.

Dependent directions are removed by exact finite-field elimination. A singular Gram form that cannot be repaired this way ends that attempt; this implementation has no lookahead recurrence. A failed block attempt consumes one of `--attempts`, then the existing scalar solvers may use the remaining budget. With a block size above one, `--attempts 1` therefore permits only the block attempt. Exhaustion proves neither inconsistency nor rank. Kernel mode rejects block sizes above one. The default remains one, since the best width depends on the matrix, modulus and machine.

Every accepted answer must satisfy every original equation after filter reconstruction, using the existing independent BigUint residual check. The certificate remains readable by earlier clients. `matrix_applications` counts vector-equivalent applications, so a width-eight pass counts as eight. The diagnostic `Sparse block search` separately reports physical blocked scans, iterations and deflations; its independent-direction count is not a rank certificate. Both paths honor the shared deadline and cooperative cancellation and write no certificate after an unfinished search. Block Wiedemann, parallel products and resumable Krylov checkpoints remain outstanding.

Three alternating-order repetitions on that laptop and the same saved matrix compare the previous scalar client, the current default scalar path and block width eight. Median native time is **40.020, 40.336 and 15.937 seconds**, respectively: block eight is about **2.51 times faster** than the prior client on this workload. Each process was pinned to the same logical CPU with the normal release profile. All nine runs return exactly the certified 9,546-entry vector and pass independent Python residual checks; the previous client also accepts the new certificate. Width eight uses 2,242 blocked matrix scans and one tail deflation. Vector-equivalent applications remain comparable, so this gain does not represent an eightfold reduction in arithmetic. The complete existing field-log bundle is also replayed to check compatibility of the signed-coefficient optimization with its rank witness. See [block validation](validation-block-linear.json) for hashes, individual timings and limits. This is one real SS-36 system, not a large-field solve or an external-library comparison.

On the local Intel Core Ultra 7 155H, a larger SS-36 sample collected 48,287 fully smooth rows in a 60-second pass over the `radius=16384`, `b-max=16384` grid with factor-base bound 100,000. The pass saved its cursor before finishing the grid. Export removed 21,530 duplicate equations, leaving 26,757 rows and 9,546 columns. Filtering retained 26,175 rows, 8,964 columns and 245,749 nonzeros. On exactly that matrix with the same filtering and seed, the previous native Wiedemann client took 132.946 seconds and 53,789 sparse applications; the conjugate-gradient path took 41.138 seconds and 17,931 applications. Both certificates returned the same vector and passed independent Python residual checks. Times include native setup, filtering and verification, excluding final file output. These are single before/after measurements, about 3.23 times faster on this sample, rather than a universal or external-library comparison. No rank certificate, field-log reconstruction or descent is established by these timings.

The scalar Wiedemann method projects repeated matrix-vector products to a scalar sequence; Berlekamp–Massey recovers its recurrence, and polynomial evaluation constructs a candidate. This follows the coordinate-recurrence approach in [Wiedemann, *Solving Sparse Linear Equations Over Finite Fields*, 1986](https://www.enseignement.polytechnique.fr/informatique/profs/Francois.Morain/Master1/Crypto/projects/Wiedemann86.pdf). Modular coefficients are encoded once; matrix multiplication special-cases the common relation exponents +1 and −1.

For square kernel searches the operator is `A`, including singular and nilpotent matrices. For rectangular searches it is `Aᵀ D A`, with a new nonzero random row diagonal `D` on each attempt. Over a finite field, its kernel must not be assumed to equal the original kernel: every candidate is tested against **all original rows of A**, and a zero vector is rejected. Projection failure can require another attempt; exhaustion never establishes full rank or inconsistency.

The rectangular affine Wiedemann route searches the sparse augmented matrix `[A|-b]` for a kernel vector `(y,t)` with `t != 0`, then returns `x=y/t`. A kernel vector with `t=0` is never accepted as an affine solution. The augmented matrix is stored sparsely, and the resulting vector is checked against the original `A*x=b` with both native and independent BigUint arithmetic. Square affine Wiedemann searches retain the existing direct operator. These bounded searches can exhaust on a consistent singular input; they are not rank certificates or guaranteed decision procedures.

`--attempts` defaults to eight (1–64); `--seed` defaults to 42 for reproducibility. Random projections use deterministic SplitMix64 and are not cryptographic randomness. Correctness does not depend on trusting a probability estimate because every result has an exact residual check. `--seconds` defaults to 600 (1–86,400). Ctrl+C, and SIGTERM on Unix, request a cooperative stop. The budget covers native setup and search, with checks between products, row groups and recurrence iterations. Input parsing, individual field operations, final independent verification and output synchronization can extend elapsed time. An unfinished or exhausted computation writes no certificate. A filesystem failure while writing can leave an incomplete output, which verification rejects; preserve it for inspection and use a fresh output path. Linear computation checkpoints are not implemented yet.

### Use several CPU cores for sparse algebra

The development client accepts `--threads 1..256` on `sieve linear`, `sieve rank` and `sieve verify-rank`. The same option controls algebra during `certify-field-logs`, `verify-field-logs`, `field-target`, `curve-target`, `field-lift`, `extend-field-logs`, `verify-log-extension`, `descend-ideal` and `prepare-descent`. The default is one. For example:

```powershell
./ecdlp.exe sieve linear --system equations/system.json --mode solve --filter --block-size 4 --threads 22 --out solution.json
./ecdlp.exe sieve rank --system equations/system.json --threads 22 --out rank.json
./ecdlp.exe sieve verify-rank --system equations/system.json --certificate rank.json --threads 22
./ecdlp.exe sieve certify-field-logs --directory equations --solution solution.json --rank rank.json --threads 22 --out field-logs
./ecdlp.exe sieve verify-field-logs field-logs --threads 22
```

One private Rust thread pool is reused throughout the command, including field-log certification and rank replay before target recovery. Large scalar/block sparse products, block Gram products, dot products, diagonal weighting, residual/direction updates and block corrections can use its workers. Wiedemann also parallelizes long reversed sequence products and recurrence-coefficient updates. Source replay checks exact norms, ideal valuations and full Schirokauer maps in independent row chunks, sharing immutable factor-base and map tables while keeping each worker's primality and exceptional-ideal caches private. Global row ordering is checked before splitting, including chunk boundaries. Source replay uses a 64-row target to limit task count; small algebra passes also stay serial below a fixed work cutoff. These cutoffs are engineering choices, not measured solve-time crossovers. On large supersingular fields, quartic lift screening also uses disjoint CPU workers when no descent workspace is supplied or its ideal-job capacity is exhausted. A saved workspace binds resumable shift progress to its certified field logs. Recursive ideal resolution, streaming relation filtering, random-vector generation, deflation compaction and some setup remain serial; this is not a fully parallel NFS implementation. Worker budgets are execution settings and do not change certificate or durable descent-workspace identities, so a resumed workspace can use a different budget.

Field-log source and unit-witness replay, including streaming-filter setup and publication, use the caller's remaining deadline and cancellation flag, including Pell-prefix replay and relation-based unit proofs. They do not start a fresh budget inside target recovery. Verification remains cooperative: parsing, factor-base setup and individual field operations can extend wall time before the next check. An interrupted replay returns an error, joins its workers and produces no certificate. Standalone verification commands without an execution budget retain their existing behavior.

Vector tasks own disjoint output chunks of at most 1,024 entries, aligned to complete rows for blocks. Paired solution/residual updates share one traversal. Exact dot-product reductions keep the same field result across worker counts; reversed products read the existing sequence directly. Block projections borrow the right-hand side, and scalar weighting reuses the block workspace. These paths avoid per-element locks and repeated input copies. Cancellation is checked before and after each chunk and before accepting the completed pass. A cancelled update may leave private scratch partially changed; callers discard it and write no certificate.

Each worker owns separate output rows. The first parallel transpose product builds a checked compressed transpose and reuses it for later passes, avoiding locks, atomic arithmetic, repeated construction and copies of the input vector. The cache stores one coefficient and source index per nonzero, plus column offsets; a temporary cursor is used during construction. This extra memory is allocated only for matrices that need a large parallel transpose product. An interrupted construction does not publish a partial cache. Deadlines and Ctrl+C are checked inside long passes, and interrupted passes never count as completed matrix applications or produce a certificate.

All arithmetic remains exact modulo the subgroup order. Parallel reductions preserve the same field result, original-equation verification and existing portable certificate formats. Thread count can change between certificate creation and replay. Correctness checks compare uncombined integer equations at every supported scalar width, all block lanes, scalar/parallel answers, complete rank witnesses, filtered reconstruction and cancellation. These tests do not count as complete curve solves. No multicore solve-time advantage is claimed until an actual original-curve recovery measures the complete pipeline on the target machine.

## Validation and remaining work

```powershell
python scripts/test_sieve.py --binary ./ecdlp.exe -v
```

Schirokauer tests compare the fixed-width implementation with independent quotient-ring arithmetic for all SS fields, test additivity and a known quartic unit, exhaust all small quotient-ring units, reject zero divisors, and verify vanishing on ell-th powers. Process tests audit all published fields, changed vectors/metadata, nonunits and immutable outputs. Polynomial tests also check small-field arithmetic and shortest-vector bounds by exhaustive enumeration, determinant edge cases, corrupt certificates, and actual pairing-image powers on all five SS curves. Process tests generate and independently audit each curve's certificate, reject changed invariants and oversized inputs, and check the fixed SS-128 fixture. Factor-base tests check all ordinary roots against exhaustive enumeration on all ten SS fields, Tonelli square roots including large two-adic orders, completeness, nonmonic exceptions, self-contained/reordered JSON and malformed inputs. Tests check native sparse solves against independent dense BigUint elimination for all 40 subgroup moduli; signed and repeated exponents, transposes, nilpotent and rectangular kernels, isotropic finite-field cases, rejected zero vectors, inconsistent systems, cancellation and deadlines are included. Filtering also has independent rank and full kernel-basis checks on 900 generated matrices over three small prime fields, repeated with tiny trace/fill limits. Process tests compare filtered/unfiltered recovery of a unique 512-variable solution, reconstruct a modular kernel, exercise singular affine solves, inconsistent equations and augmented rectangular cores, and check independent Python residuals, certificate tampering, immutable outputs and actual bounded unfinished runs. Additional tests rebuild real logarithm bundles, reject changed equations and unit proofs, check full-width coefficients on rectangular affine systems, and verify a certificate from the previous native client. The saved-sample measurements above exercise actual relation matrices, but do not establish complete NFS performance.

The native baseline now includes an opt-in blocked affine solver. Block Wiedemann, fast polynomial/approximant-basis algorithms, measured multicore scaling, resumable Krylov sequences and representative large-matrix performance remain outstanding. The fixed SS family now has certified unit projections, special-q collection and supplied-relation log extension. The full native pipeline still needs polynomial quality comparisons and tower variants, exceptional ideal arithmetic for additional polynomial families, tower-field unit projections, scalable multi-q scheduling and cofactorization, higher-degree/large-scale filtering, full-rank SS-128 logarithms, full-scale individual descent, suitable BN/BLS extension-field pairings and independent complete finite-field solves. No state-of-the-art NFS performance is claimed by this component alone.
