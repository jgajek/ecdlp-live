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
    /// Largest rectangular row end inside an exact physical coordinate box.
    /// Absolute endpoint bounds are attainable on the symmetric i interval.
    pub fn fit_b_max(&self, radius: u32, first: u32, last: u32, bound: u32) -> Result<Option<u32>> {
        if !(1..=1_000_000).contains(&bound)
            || !(1..=1_000_000).contains(&radius)
            || first == 0
            || first > last
            || last > 1_000_000
        {
            return Err("invalid physical q bound or row range".into());
        }
        let mut end = u64::from(last);
        for k in 0..2 {
            let fixed = self.basis[0][k].unsigned_abs() * u64::from(radius);
            let Some(room) = u64::from(bound).checked_sub(fixed) else {
                return Ok(None);
            };
            let coefficient = self.basis[1][k].unsigned_abs();
            if let Some(limit) = room.checked_div(coefficient) {
                end = end.min(limit);
            }
        }
        Ok((end >= u64::from(first)).then_some(end as u32))
    }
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
        if self.basis != expected.basis {
            return Err("special-q requires its canonical reduced basis".into());
        }
        if job.quadratic_only() && self.side != 1 {
            return Err("quadratic-only special-q must use the quadratic side".into());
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
    buckets: Option<BucketPlan>,
}
struct BucketRoot {
    entry: u32,
    basis: [[i32; 2]; 2],
}
#[derive(Clone, Copy)]
struct BucketHit {
    entry: u32,
    offset: u32,
}
struct Window {
    start: u32,
    end: u32,
    hits: Option<Vec<Vec<BucketHit>>>,
}
struct BucketPlan {
    direct: [Vec<usize>; 2],
    roots: [Vec<BucketRoot>; 2],
    windows: [RefCell<Option<Window>>; 2],
    max_hits: usize,
}
const BUCKET_CELLS: u64 = 65536;
const BUCKET_HITS: usize = 262144;
impl SievePlan {
    #[cfg(test)]
    pub fn new(plan: &Plan, entries: &[Vec<(u32, u32)>; 2]) -> Self {
        Self::new_selected(plan, entries, false)
    }
    pub fn new_selected(plan: &Plan, entries: &[Vec<(u32, u32)>; 2], quadratic_only: bool) -> Self {
        let mut compiled: [Vec<Entry>; 2] = std::array::from_fn(|side| {
            Vec::with_capacity(if quadratic_only && side == 0 {
                0
            } else {
                entries[side].len()
            })
        });
        let mut offsets = [0, 0];
        while (0..2).any(|s| (!quadratic_only || s == 1) && offsets[s] < entries[s].len()) {
            let prime = (0..2)
                .filter(|&s| !quadratic_only || s == 1)
                .filter_map(|s| entries[s].get(offsets[s]).map(|e| e.0))
                .min()
                .unwrap();
            let modulus = u64::from(prime);
            // Phi8 and a quadratic supply at most six ordinary roots at a prime.
            // Invert the product once, then recover each nonzero inverse.
            let mut pending = [(0usize, 0u32, 0u64, 0u64, 0u64); 6];
            let mut count = 0;
            let mut product = 1;
            let mut nonzero = false;
            for side in 0..2 {
                if quadratic_only && side == 0 {
                    continue;
                }
                while let Some(&(q, root)) = entries[side].get(offsets[side]) {
                    if q != prime {
                        break;
                    }
                    let alpha = (i128::from(plan.basis[0][0])
                        + i128::from(root) * i128::from(plan.basis[0][1]))
                    .rem_euclid(i128::from(prime)) as u64;
                    let beta = (i128::from(plan.basis[1][0])
                        + i128::from(root) * i128::from(plan.basis[1][1]))
                    .rem_euclid(i128::from(prime)) as u64;
                    pending[count] = (side, root, alpha, beta, product);
                    count += 1;
                    offsets[side] += 1;
                    if alpha != 0 {
                        product = product * alpha % modulus;
                        nonzero = true;
                    }
                }
            }
            let mut inverse = if nonzero {
                power_mod(product, modulus - 2, modulus)
            } else {
                0
            };
            let mut inverses = [0; 6];
            for i in (0..count).rev() {
                let (_, _, alpha, _, prefix) = pending[i];
                if alpha != 0 {
                    inverses[i] = inverse * prefix % modulus;
                    inverse = inverse * alpha % modulus;
                }
            }
            for i in 0..count {
                let (side, root, alpha, beta, _) = pending[i];
                let direction = if alpha != 0 {
                    Direction::Slope((beta * inverses[i] % modulus) as u32)
                } else if beta == 0 {
                    Direction::All
                } else {
                    Direction::Vertical
                };
                compiled[side].push(Entry {
                    prime,
                    root,
                    direction,
                });
            }
        }
        Self {
            entries: compiled,
            buckets: None,
        }
    }
    pub(super) fn enable_buckets(&mut self, radius: u32, b_max: u32) {
        if 2 * u64::from(radius) + 1 > 1024 || b_max < 16 {
            return;
        }
        let mut direct: [Vec<usize>; 2] = std::array::from_fn(|_| Vec::new());
        let mut roots: [Vec<BucketRoot>; 2] = std::array::from_fn(|_| Vec::new());
        for side in 0..2 {
            for (index, entry) in self.entries[side].iter().enumerate() {
                if let Direction::Slope(slope) = entry.direction {
                    if entry.prime > 1024 {
                        let p = Plan::new(0, u64::from(entry.prime), u64::from(slope))
                            .expect("proved word prime and slope");
                        let basis = p
                            .basis
                            .map(|b| b.map(|x| i32::try_from(x).expect("factor-base bound")));
                        roots[side].push(BucketRoot {
                            entry: index as u32,
                            basis,
                        });
                        continue;
                    }
                }
                direct[side].push(index);
            }
        }
        self.buckets = Some(BucketPlan {
            direct,
            roots,
            windows: std::array::from_fn(|_| RefCell::new(None)),
            max_hits: BUCKET_HITS,
        });
    }
    fn window(&self, plan: &BucketPlan, side: usize, start: u32, ctx: &Context) -> Window {
        let (radius, b_max) = ctx.grid;
        let width = 2 * u64::from(radius) + 1;
        let first = i64::from(ctx.sampling.shift(start));
        let mut low = 1;
        let mut high = (BUCKET_CELLS / width).min(u64::from(b_max - start + 1)) as u32;
        while low < high {
            let h = low + (high - low).div_ceil(2);
            let last = i64::from(ctx.sampling.shift(start + h - 1));
            if (width + first.abs_diff(last)) * u64::from(h) <= BUCKET_CELLS {
                low = h;
            } else {
                high = h - 1;
            }
        }
        let end = start + low - 1;
        if low < 8 {
            return Window {
                start,
                end,
                hits: None,
            };
        }
        let last = i64::from(ctx.sampling.shift(end));
        // The fixed-point strip center is monotone. Its endpoint envelope
        // contains every row, including negative slopes and rounding jumps.
        let bounds = [
            first.min(last) - i64::from(radius),
            first.max(last) + i64::from(radius),
            i64::from(start),
            i64::from(end),
        ];
        let mut hits = vec![Vec::new(); low as usize];
        let mut count = 0;
        for root in &plan.roots[side] {
            let complete = buckets::enumerate(root.basis, bounds, |i, j| {
                let offset = i - i64::from(ctx.sampling.shift(j)) + i64::from(radius);
                if offset >= 0 && (offset as u64) < width {
                    if count == plan.max_hits {
                        return false;
                    }
                    hits[(j - start) as usize].push(BucketHit {
                        entry: root.entry,
                        offset: offset as u32,
                    });
                    count += 1;
                }
                true
            });
            if !complete {
                // No divisions have happened yet. Discard the partial window
                // so the caller can scan every entry without losing a hit.
                return Window {
                    start,
                    end,
                    hits: None,
                };
            }
        }
        Window {
            start,
            end,
            hits: Some(hits),
        }
    }
    fn bucket_divide<N: Norm>(
        &self,
        plan: &BucketPlan,
        sieve: &mut Sieve<N>,
        side: usize,
        lo: i32,
        j: u32,
        ctx: &Context,
    ) -> bool {
        if j == 0 || j > ctx.grid.1 {
            return false;
        }
        let first = i64::from(lo) - i64::from(ctx.sampling.shift(j)) + i64::from(ctx.grid.0);
        let width = 2 * i64::from(ctx.grid.0) + 1;
        if first < 0 || first + sieve.remaining.len() as i64 > width {
            return false;
        }
        let mut cache = plan.windows[side].borrow_mut();
        if cache.as_ref().is_none_or(|w| j < w.start || j > w.end) {
            *cache = Some(self.window(plan, side, j, ctx));
        }
        let window = cache.as_ref().unwrap();
        let Some(hits) = &window.hits else {
            return false;
        };
        let inverses = &ctx.sieve().inverse[side];
        for &index in &plan.direct[side] {
            Self::divide_entry(&self.entries[side][index], sieve, lo, j, inverses[index]);
        }
        for hit in &hits[(j - window.start) as usize] {
            let cell = i64::from(hit.offset) - first;
            if cell < 0 || cell as usize >= sieve.remaining.len() {
                continue;
            }
            let entry = &self.entries[side][hit.entry as usize];
            let e = sieve.remaining[cell as usize]
                .strip_cached(u64::from(entry.prime), inverses[hit.entry as usize]);
            if e != 0 {
                sieve.push(cell as usize, entry.prime, entry.root, e);
            }
        }
        true
    }
    fn divide<N: Norm>(&self, sieve: &mut Sieve<N>, side: usize, lo: i32, j: u32, ctx: &Context) {
        if self
            .buckets
            .as_ref()
            .is_some_and(|p| self.bucket_divide(p, sieve, side, lo, j, ctx))
        {
            return;
        }
        let inverses = &ctx.sieve().inverse[side];
        for (index, entry) in self.entries[side].iter().enumerate() {
            Self::divide_entry(entry, sieve, lo, j, inverses[index]);
        }
    }
    fn divide_entry<N: Norm>(entry: &Entry, sieve: &mut Sieve<N>, lo: i32, j: u32, inverse: u64) {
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
            Direction::Vertical => return,
        };
        for cell in (first..sieve.remaining.len()).step_by(step) {
            let n = &mut sieve.remaining[cell];
            let exponent = n.strip_cached(u64::from(entry.prime), inverse);
            if exponent == 0 {
                continue;
            }
            sieve.push(cell, entry.prime, entry.root, exponent);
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
            if ctx.quadratic_only {
                N::from_u128(1)
            } else {
                forms[0].remove_two(a & 1 != 0 && b & 1 != 0)
            }
        } else {
            N::from_u128(0)
        });
        values[1].push(if active { forms[1] } else { N::from_u128(0) });
    }
    let compiled = ctx
        .sieve()
        .lattice
        .as_ref()
        .expect("validated special-q sieve plan");
    let mut sieves = values.map(Sieve::new);
    if ctx.forced_special {
        sieves[plan.side].strip_special(plan.prime, plan.root)?;
    }
    Ok(finish_sieves(ctx, sieves, pair, |sieve, side| {
        compiled.divide(sieve, side, lo, j, ctx)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_bucket_overflow_falls_back_without_losing_factors() {
        let mut job = super::super::tests::job("ss-36", 4096);
        job.radius = 8;
        job.b_max = 32;
        let base = Context::new(&job).unwrap();
        let (q, r) = base.entries[1]
            .iter()
            .copied()
            .find(|&(p, _)| p > 100)
            .unwrap();
        let plan = Plan::new(1, q.into(), r.into()).unwrap();
        job.special_q = Some(plan.clone());
        job.method = LATTICE_METHOD.into();
        let ctx = Context::new(&job).unwrap();
        let direct = SievePlan::new(&plan, &ctx.entries);
        for cap in [BUCKET_HITS, 0] {
            let mut bucket = SievePlan::new(&plan, &ctx.entries);
            bucket.enable_buckets(8, 32);
            bucket.buckets.as_mut().unwrap().max_hits = cap;
            for j in [1, 2, 16, 32, 7] {
                for side in 0..2 {
                    let values: Vec<_> = (-8..=8)
                        .map(|i| {
                            let (a, b) = plan.pair(i, j);
                            if !ctx.admissible(a, b) {
                                return 0;
                            }
                            let n = ctx.forms(a, b)[side].unsigned_abs();
                            if side == 0 {
                                n >> u32::from(a & 1 != 0 && b & 1 != 0)
                            } else {
                                n
                            }
                        })
                        .collect();
                    let mut reference = Sieve::new(values.clone());
                    let mut actual = Sieve::new(values);
                    direct.divide(&mut reference, side, -8, j, &ctx);
                    bucket.divide(&mut actual, side, -8, j, &ctx);
                    assert_eq!(actual.remaining, reference.remaining);
                    for cell in 0..17 {
                        assert_eq!(actual.powers(cell), reference.powers(cell));
                    }
                }
            }
            let disabled = bucket
                .buckets
                .as_ref()
                .unwrap()
                .windows
                .iter()
                .any(|w| w.borrow().as_ref().is_some_and(|w| w.hits.is_none()));
            assert_eq!(disabled, cap == 0);
        }
    }
    #[test]
    fn grouped_inverses_preserve_every_root_direction_and_entry_order() {
        for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
            let job = super::super::tests::job(curve, 257);
            let ctx = Context::new(&job).unwrap();
            for (q, r) in [(2, 0), (101, 37), (113, 112), (999999999989, 170291608419)] {
                let plan = Plan::new(1, q, r).unwrap();
                let compiled = SievePlan::new(&plan, &ctx.entries);
                for side in 0..2 {
                    assert_eq!(compiled.entries[side].len(), ctx.entries[side].len());
                    for (actual, &(prime, root)) in
                        compiled.entries[side].iter().zip(&ctx.entries[side])
                    {
                        assert_eq!((actual.prime, actual.root), (prime, root));
                        let m = i128::from(prime);
                        let a = (i128::from(plan.basis[0][0])
                            + i128::from(root) * i128::from(plan.basis[0][1]))
                        .rem_euclid(m);
                        let b = (i128::from(plan.basis[1][0])
                            + i128::from(root) * i128::from(plan.basis[1][1]))
                        .rem_euclid(m);
                        match actual.direction {
                            Direction::Slope(s) => {
                                assert_ne!(a, 0);
                                assert_eq!(a * i128::from(s) % m, b);
                            }
                            Direction::All => assert_eq!((a, b), (0, 0)),
                            Direction::Vertical => {
                                assert_eq!(a, 0);
                                assert_ne!(b, 0);
                            }
                        }
                    }
                }
            }
        }
    }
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
