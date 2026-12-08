//! Exact two-dimensional special-q lattices and transformed root progressions.
//! Ordinary special-q ideals may be inside the factor base or the cofactor plan.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub side: usize,
    pub prime: u64,
    pub root: u64,
    pub basis: [[i64; 2]; 2],
}
fn dot(a: [i64; 2], b: [i64; 2]) -> i128 {
    i128::from(a[0]) * i128::from(b[0]) + i128::from(a[1]) * i128::from(b[1])
}
impl Plan {
    pub fn new(side: usize, prime: u64, root: u64) -> Result<Self> {
        if side > 1 || !(2..=1_000_000_000_000).contains(&prime) || root >= prime {
            return Err("invalid special-q side, prime or root".into());
        }
        let mut basis = [[prime as i64, 0], [-(root as i64), 1]];
        loop {
            if dot(basis[1], basis[1]) < dot(basis[0], basis[0]) {
                basis.swap(0, 1);
            }
            let norm = dot(basis[0], basis[0]);
            let product = dot(basis[0], basis[1]);
            let mut multiple = product.div_euclid(norm);
            // Deterministic nearest integer; exact half ties round downward.
            if 2 * product.rem_euclid(norm) > norm {
                multiple += 1;
            }
            if multiple == 0 {
                break;
            }
            let [short, long] = &mut basis;
            for (target, &entry) in long.iter_mut().zip(short.iter()) {
                *target = (i128::from(*target) - multiple * i128::from(entry))
                    .try_into()
                    .map_err(|_| "special-q basis overflow")?;
            }
        }
        Ok(Self {
            side,
            prime,
            root,
            basis,
        })
    }
    pub fn verify(&self, job: &Manifest, entries: &[Vec<(u32, u32)>; 2]) -> Result<()> {
        let expected = Self::new(self.side, self.prime, self.root)?;
        if self.basis != expected.basis || job.quadratic_only() {
            return Err(
                "special-q requires its canonical reduced basis and a two-sided collection".into(),
            );
        }
        if self.prime <= u64::from(job.factor_base.bound()) {
            if !entries[self.side].contains(&(self.prime as u32, self.root as u32)) {
                return Err("unrecognized ordinary special-q ideal".into());
            }
        } else if !job
            .large_primes
            .as_ref()
            .is_some_and(|p| self.prime <= p.bound)
        {
            return Err(
                "special-q above the factor base requires a large-prime plan containing q".into(),
            );
        }
        for k in 0..2 {
            let bound = self.basis[0][k].unsigned_abs() * u64::from(job.radius)
                + self.basis[1][k].unsigned_abs() * u64::from(job.b_max);
            if !job.quadratic_root && bound > 1_000_000 {
                return Err("special-q transformed coefficients exceed one million; reduce --radius/--b-max".into());
            }
        }
        Ok(())
    }
    pub fn pair(&self, i: i32, j: u32) -> (i32, u32) {
        let mut a = self.basis[0][0] * i64::from(i) + self.basis[1][0] * i64::from(j);
        let mut b = self.basis[0][1] * i64::from(i) + self.basis[1][1] * i64::from(j);
        if b < 0 {
            a = -a;
            b = -b;
        }
        // Context validation bounds the whole coordinate box before use.
        (a as i32, b as u32)
    }
}

enum Direction {
    Slope(u32),
    Vertical,
    All,
}
struct Entry {
    prime: u32,
    root: u32,
    direction: Direction,
}
pub(super) struct SievePlan {
    entries: [Vec<Entry>; 2],
}
impl SievePlan {
    pub fn new(plan: &Plan, entries: &[Vec<(u32, u32)>; 2]) -> Self {
        Self {
            entries: entries.each_ref().map(|side| {
                side.iter()
                    .map(|&(prime, root)| {
                        let q = i128::from(prime);
                        let alpha = (i128::from(plan.basis[0][0])
                            + i128::from(root) * i128::from(plan.basis[0][1]))
                        .rem_euclid(q) as u64;
                        let beta = (i128::from(plan.basis[1][0])
                            + i128::from(root) * i128::from(plan.basis[1][1]))
                        .rem_euclid(q) as u64;
                        let direction = if alpha != 0 {
                            Direction::Slope(
                                (beta * power_mod(alpha, u64::from(prime) - 2, u64::from(prime))
                                    % u64::from(prime)) as u32,
                            )
                        } else if beta == 0 {
                            Direction::All
                        } else {
                            Direction::Vertical
                        };
                        Entry {
                            prime,
                            root,
                            direction,
                        }
                    })
                    .collect()
            }),
        }
    }
    fn divide<N: Norm>(&self, sieve: &mut Sieve<N>, side: usize, lo: i32, j: u32) {
        for entry in &self.entries[side] {
            let q = i64::from(entry.prime);
            let (first, step) = match entry.direction {
                Direction::Slope(root) => {
                    let residue = (-(i64::from(j) * i64::from(root))).rem_euclid(q);
                    (
                        (residue - i64::from(lo).rem_euclid(q)).rem_euclid(q) as usize,
                        entry.prime as usize,
                    )
                }
                Direction::All => (0, 1),
                Direction::Vertical if j.is_multiple_of(entry.prime) => (0, 1),
                Direction::Vertical => continue,
            };
            for cell in (first..sieve.remaining.len()).step_by(step) {
                let n = &mut sieve.remaining[cell];
                let exponent = n.strip(u64::from(entry.prime));
                if exponent == 0 {
                    continue;
                }
                sieve.push(cell, entry.prime, entry.root, exponent);
            }
        }
    }
}
#[cfg(test)]
pub(super) fn block(ctx: &Context, plan: &Plan, lo: i32, j: u32, len: usize) -> Result<[Sieve; 2]> {
    block_with::<u128>(ctx, &u128::prepare(&ctx.model), plan, lo, j, len)
}
pub(super) fn block_with<N: Norm>(
    ctx: &Context,
    form: &N::Form,
    plan: &Plan,
    lo: i32,
    j: u32,
    len: usize,
) -> Result<[Sieve<N>; 2]> {
    let pair = |cell| plan.pair(lo + cell as i32, j);
    let mut values: [Vec<N>; 2] = std::array::from_fn(|_| Vec::with_capacity(len));
    for cell in 0..len {
        let (a, b) = pair(cell);
        let forms = N::forms(form, a, b);
        let active = b != 0 && ctx.admissible(a, b);
        values[0].push(if active {
            forms[0].remove_two(a & 1 != 0 && b & 1 != 0)
        } else {
            N::from_u128(0)
        });
        values[1].push(if active { forms[1] } else { N::from_u128(0) });
    }
    let compiled = ctx
        .lattice
        .as_ref()
        .expect("validated special-q sieve plan");
    let mut sieves = values.map(Sieve::new);
    if ctx.forced_special {
        sieves[plan.side].strip_special(plan.prime, plan.root)?;
    }
    Ok(finish_sieves(ctx, sieves, pair, |sieve, side| {
        compiled.divide(sieve, side, lo, j)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forced_powers_consume_large_prime_slots_and_wide_bases_are_exact() {
        let mut job = super::super::tests::job("ss-36", 100);
        job.method = LARGE_METHOD.into();
        job.large_primes = Some(LargePrimePlan {
            bound: 1000000,
            max_per_side: 2,
            cofactor_work: 10000,
        });
        let ctx = Context::new(&job).unwrap();
        let q = 113u64;
        let mut sieve = Sieve::new(vec![
            0,
            u128::from(q),
            u128::from(q).pow(2),
            u128::from(q).pow(3),
            u128::from(q) * 127,
        ]);
        sieve.strip_special(q, 1).unwrap();
        assert_eq!(sieve.remaining, [0, 1, 1, 1, 127]);
        assert_eq!(
            (0..5).map(|i| sieve.forced_count(i)).collect::<Vec<_>>(),
            [0, 1, 2, 3, 1]
        );
        assert_eq!(
            (0..5)
                .map(|i| ctx.residual_cap(&sieve, i))
                .collect::<Vec<_>>(),
            [1000000000000, 1000000, 1, 0, 1000000]
        );
        assert_eq!(
            sieve.powers(2),
            vec![Power {
                prime: q,
                root: 1,
                exponent: 2
            }]
        );
        assert!(Sieve::new(vec![114]).strip_special(q, 1).is_err());
        sieve.remaining[2] = 127;
        let sieves = [sieve, Sieve::new(vec![1; 5])];
        for cell in [2, 3] {
            assert!(matches!(
                candidate(&ctx, &job, &sieves, cell, 0, None).unwrap(),
                Candidate::Rejected
            ));
        }
        let mut wide = super::super::tests::job("ss-128", 1000);
        wide.radius = 1;
        wide.b_max = 1;
        wide.method = LATTICE_LARGE_METHOD.into();
        wide.large_primes = Some(LargePrimePlan {
            bound: 1_000_000_000_000,
            max_per_side: 2,
            cofactor_work: 1000,
        });
        wide.special_q = Some(Plan::new(1, 34359738467, 32025845577).unwrap());
        let wide_ctx = Context::new(&wide).unwrap();
        let compiled = block(&wide_ctx, wide.special_q.as_ref().unwrap(), -1, 1, 3).unwrap();
        assert!(compiled[1].special.is_some());
        for cell in 0..3 {
            if compiled[1].remaining[cell] != 0 {
                assert!(compiled[1].forced_count(cell) >= 1);
            }
        }
        for q in [4294967311, 999999999989, 1_000_000_000_000] {
            for r in [0, 1, q / 2, q - 1] {
                let plan = Plan::new(1, q, r).unwrap();
                let [x, y] = plan.basis;
                assert_eq!(
                    (i128::from(x[0]) * i128::from(y[1]) - i128::from(x[1]) * i128::from(y[0]))
                        .unsigned_abs(),
                    u128::from(q)
                );
                assert!(dot(x, x) <= dot(y, y) && 2 * dot(x, y).abs() <= dot(x, x));
                for vector in [x, y] {
                    assert_eq!(
                        (i128::from(vector[0]) + i128::from(r) * i128::from(vector[1]))
                            .rem_euclid(i128::from(q)),
                        0
                    );
                }
            }
        }
    }
    #[test]
    fn large_special_q_stripping_matches_direct_valuation_on_all_ss_sides() {
        for curve in ["ss-36", "ss-52", "ss-128"] {
            let original = super::super::tests::job(curve, 100);
            let reference = Context::new(&original).unwrap();
            let expanded = super::super::tests::job(curve, 1000);
            for side in 0..2 {
                let (q, r) = expanded
                    .factor_base
                    .entries(side)
                    .into_iter()
                    .find(|e| e.0 > 100)
                    .unwrap();
                let mut job = original.clone();
                job.method = LATTICE_LARGE_METHOD.into();
                job.radius = 10;
                job.b_max = 10;
                job.large_primes = Some(LargePrimePlan {
                    bound: 1000000000,
                    max_per_side: 2,
                    cofactor_work: 10000,
                });
                job.special_q = Some(Plan::new(side, q.into(), r.into()).unwrap());
                for first in [None, Some(0), Some(1)] {
                    let mut ctx = Context::new(&job).unwrap();
                    if let Some(first) = first {
                        ctx.secondary =
                            Some((first, secondary::ProductTree::new(&ctx.entries[1 - first])));
                    }
                    for j in 1..=10 {
                        let actual =
                            block(&ctx, job.special_q.as_ref().unwrap(), -10, j, 21).unwrap();
                        for cell in 0..21 {
                            let (a, b) = job.special_q.as_ref().unwrap().pair(cell as i32 - 10, j);
                            if b == 0 {
                                assert!(actual.iter().all(|s| s.remaining[cell] == 0));
                                continue;
                            }
                            let expected = super::super::block(&reference, a, b, 1);
                            let mut remaining = expected.each_ref().map(|s| s.remaining[0]);
                            let mut powers = expected.each_ref().map(|s| s.powers(0));
                            let mut exponent = 0;
                            while remaining[side] != 0
                                && remaining[side].is_multiple_of(u128::from(q))
                            {
                                remaining[side] /= u128::from(q);
                                exponent += 1;
                            }
                            assert_eq!(actual[side].forced_count(cell), exponent);
                            if exponent != 0 {
                                powers[side].push(Power {
                                    prime: q.into(),
                                    root: r.into(),
                                    exponent,
                                });
                                powers[side].sort_unstable_by_key(|p| p.prime);
                            }
                            let survives = first.is_none_or(|s| {
                                remaining[s] != 0
                                    && remaining[s] <= ctx.residual_cap(&actual[s], cell)
                            });
                            for s in 0..2 {
                                if survives || first == Some(s) {
                                    assert_eq!(
                                        actual[s].remaining[cell], remaining[s],
                                        "{curve} ({a},{b}) side={s}"
                                    );
                                    assert_eq!(actual[s].powers(cell), powers[s]);
                                }
                            }
                        }
                    }
                }
                let mut invalid = job.clone();
                invalid.special_q = Some(Plan::new(side, 111, 0).unwrap());
                assert!(Context::new(&invalid).is_err());
                invalid.special_q = Some(Plan::new(side, q.into(), 0).unwrap());
                assert!(Context::new(&invalid).is_err());
            }
        }
    }
    #[test]
    fn reduced_bases_have_exact_index_and_unique_signed_grid_representatives() {
        for q in 2..=127 {
            for r in 0..q {
                let plan = Plan::new(0, q, r).unwrap();
                let [x, y] = plan.basis;
                let determinant = x[0] * y[1] - x[1] * y[0];
                assert_eq!(determinant.unsigned_abs(), q);
                assert!(dot(x, x) <= dot(y, y));
                assert!(2 * dot(x, y).abs() <= dot(x, x));
                let mut seen = BTreeSet::new();
                for j in 1..=8 {
                    for i in -8..=8 {
                        let (a, b) = plan.pair(i, j);
                        assert_eq!(
                            (i64::from(a) + r as i64 * i64::from(b)).rem_euclid(q as i64),
                            0
                        );
                        assert!(seen.insert((a, b)));
                        let ni = i64::from(a) * y[1] - i64::from(b) * y[0];
                        let nj = x[0] * i64::from(b) - x[1] * i64::from(a);
                        assert_eq!(ni % determinant, 0);
                        assert_eq!(nj % determinant, 0);
                        assert_eq!((ni / determinant).abs(), i64::from(i).abs());
                        assert_eq!((nj / determinant).abs(), i64::from(j));
                    }
                }
            }
        }
    }
    #[test]
    fn transformed_progressions_match_independent_rectangular_sieving_on_every_cell() {
        for curve in ["ss-36", "ss-52", "ss-128"] {
            let original = super::super::tests::job(curve, 1000);
            let reference = Context::new(&original).unwrap();
            for side in 0..2 {
                for &(q, r) in reference.entries[side]
                    .iter()
                    .take(2)
                    .chain(reference.entries[side].iter().rev().take(2))
                {
                    let mut job = original.clone();
                    job.radius = 20;
                    job.b_max = 20;
                    job.method = LATTICE_METHOD.into();
                    job.special_q = Some(Plan::new(side, q.into(), r.into()).unwrap());
                    for first in [None, Some(0), Some(1)] {
                        let mut ctx = Context::new(&job).unwrap();
                        if let Some(first) = first {
                            ctx.secondary =
                                Some((first, secondary::ProductTree::new(&ctx.entries[1 - first])));
                        }
                        for j in 1..=20 {
                            let sieves =
                                block(&ctx, job.special_q.as_ref().unwrap(), -20, j, 41).unwrap();
                            for cell in 0..41 {
                                let (a, b) =
                                    job.special_q.as_ref().unwrap().pair(cell as i32 - 20, j);
                                if b == 0 {
                                    assert!(sieves.iter().all(|s| s.remaining[cell] == 0));
                                    continue;
                                }
                                let expected = super::super::block(&reference, a, b, 1);
                                let survives = first.is_none_or(|side| {
                                    expected[side].remaining[0] != 0
                                        && expected[side].remaining[0] <= ctx.survivor_cap
                                });
                                for s in 0..2 {
                                    if survives || first == Some(s) {
                                        assert_eq!(
                                            sieves[s].remaining[cell], expected[s].remaining[0],
                                            "{curve} q={q} r={r} ({a},{b}) side={s}"
                                        );
                                        assert_eq!(sieves[s].powers(cell), expected[s].powers(0));
                                    }
                                }
                            }
                        }
                    }
                    let mut malformed = job.clone();
                    malformed.special_q.as_mut().unwrap().basis[0][0] += 1;
                    assert!(Context::new(&malformed).is_err());
                    malformed = job.clone();
                    malformed.radius = 1_000_000;
                    malformed.b_max = 1_000_000;
                    assert!(Context::new(&malformed).is_err());
                }
            }
        }
    }
}
