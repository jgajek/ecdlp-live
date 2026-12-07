//! Exact two-dimensional special-q lattices and transformed root progressions.
//! The initial implementation targets a verified ordinary factor-base ideal.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub side: usize,
    pub prime: u32,
    pub root: u32,
    pub basis: [[i64; 2]; 2],
}
fn dot(a: [i64; 2], b: [i64; 2]) -> i128 {
    i128::from(a[0]) * i128::from(b[0]) + i128::from(a[1]) * i128::from(b[1])
}
impl Plan {
    pub fn new(side: usize, prime: u32, root: u32) -> Result<Self> {
        if side > 1 || !(2..=1_000_000).contains(&prime) || root >= prime {
            return Err("invalid special-q side, prime or root".into());
        }
        let mut basis = [[i64::from(prime), 0], [-i64::from(root), 1]];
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
        if self.basis != expected.basis
            || job.quadratic_only()
            || !entries[self.side].contains(&(self.prime, self.root))
        {
            return Err("special-q must be a verified ordinary factor-base ideal with its canonical reduced basis".into());
        }
        for k in 0..2 {
            let bound = self.basis[0][k].unsigned_abs() * u64::from(job.radius)
                + self.basis[1][k].unsigned_abs() * u64::from(job.b_max);
            if bound > 1_000_000 {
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
    fn divide(&self, sieve: &mut Sieve, side: usize, lo: i32, j: u32) {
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
                if *n == 0 || !n.is_multiple_of(u128::from(entry.prime)) {
                    continue;
                }
                let mut exponent = 0;
                while n.is_multiple_of(u128::from(entry.prime)) {
                    *n /= u128::from(entry.prime);
                    exponent += 1;
                }
                sieve.push(cell, entry.prime, entry.root, exponent);
            }
        }
    }
}
pub(super) fn block(ctx: &Context, plan: &Plan, lo: i32, j: u32, len: usize) -> [Sieve; 2] {
    let pair = |cell| plan.pair(lo + cell as i32, j);
    let mut values: [Vec<u128>; 2] = std::array::from_fn(|_| Vec::with_capacity(len));
    for cell in 0..len {
        let (a, b) = pair(cell);
        let forms = ctx.forms(a, b);
        let active = b != 0 && ctx.admissible(a, b);
        values[0].push(if active {
            forms[0] as u128 >> u32::from(a & 1 != 0 && b & 1 != 0)
        } else {
            0
        });
        values[1].push(if active { forms[1].unsigned_abs() } else { 0 });
    }
    let compiled = ctx
        .lattice
        .as_ref()
        .expect("validated special-q sieve plan");
    finish_sieves(ctx, values.map(Sieve::new), pair, |sieve, side| {
        compiled.divide(sieve, side, lo, j)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reduced_bases_have_exact_index_and_unique_signed_grid_representatives() {
        for q in 2..=127 {
            for r in 0..q {
                let plan = Plan::new(0, q, r).unwrap();
                let [x, y] = plan.basis;
                let determinant = x[0] * y[1] - x[1] * y[0];
                assert_eq!(determinant.unsigned_abs(), u64::from(q));
                assert!(dot(x, x) <= dot(y, y));
                assert!(2 * dot(x, y).abs() <= dot(x, x));
                let mut seen = BTreeSet::new();
                for j in 1..=8 {
                    for i in -8..=8 {
                        let (a, b) = plan.pair(i, j);
                        assert_eq!(
                            (i64::from(a) + i64::from(r) * i64::from(b)).rem_euclid(i64::from(q)),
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
                    job.special_q = Some(Plan::new(side, q, r).unwrap());
                    for first in [None, Some(0), Some(1)] {
                        let mut ctx = Context::new(&job).unwrap();
                        if let Some(first) = first {
                            ctx.secondary =
                                Some((first, secondary::ProductTree::new(&ctx.entries[1 - first])));
                        }
                        for j in 1..=20 {
                            let sieves = block(&ctx, job.special_q.as_ref().unwrap(), -20, j, 41);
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
