//! Native two-stage ECM. Only independently checked proper divisors escape.
//! Suyama parameters and Montgomery X:Z arithmetic avoid inversions in walks.
use super::*;

const D: u32 = 210;
const HALF: usize = (D / 2) as usize;
const STAGE1_BATCH: usize = 32;
const STAGE2_BATCH: usize = 128;

pub(super) struct Plan {
    pub(super) powers: Vec<(u32, u64)>,
    pub(super) stage2: Vec<u32>,
    direct: Vec<u32>,
    pairs: Vec<(u32, u16)>,
    pub curves: u32,
}
impl Plan {
    pub fn new(b1: u32, b2: u32, curves: u32) -> Result<Self> {
        if !(2..=1000000).contains(&b1)
            || !(b1..=1000000).contains(&b2)
            || !(1..=4096).contains(&curves)
        {
            return Err("ECM requires 2 <= B1 <= B2 <= 1000000 and 1–4096 curves".into());
        }
        let primes = super::super::factor_base::primes(b2)?;
        let mut powers = Vec::new();
        let mut stage2 = Vec::new();
        let mut direct = Vec::new();
        let mut pairs = Vec::new();
        for prime in primes {
            if prime <= b1 {
                let p = u64::from(prime);
                let mut power = p;
                while power <= u64::from(b1) / p {
                    power *= p;
                }
                powers.push((prime, power));
            } else if prime <= HALF as u32 {
                stage2.push(prime);
                direct.push(prime);
            } else {
                stage2.push(prime);
                let k = (prime + D / 2) / D;
                let j = prime.abs_diff(k * D) as u16;
                pairs.push((k, j));
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        Ok(Self {
            powers,
            stage2,
            direct,
            pairs,
            curves,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Point<const L: usize> {
    x: Uint<L>,
    z: Uint<L>,
}
enum Check {
    Clear,
    Factor(BigUint),
    Degenerate,
}
enum Setup<const L: usize> {
    Curve(Point<L>, Uint<L>),
    Factor(BigUint),
    Unusable,
}
impl<const L: usize> Arithmetic<L> {
    fn divisor(&self, value: Uint<L>, work: &mut Work) -> Option<BigUint> {
        if !work.take(1) {
            return None;
        }
        Some(gcd(fixed::integer(value), self.n.clone()))
    }
    fn point_check(&self, p: Point<L>, work: &mut Work) -> Option<Check> {
        let z = self.divisor(p.z, work)?;
        if z > BigUint::one() && z < self.n {
            return Some(Check::Factor(z));
        }
        let x = self.divisor(p.x, work)?;
        if x > BigUint::one() && x < self.n {
            return Some(Check::Factor(x));
        }
        Some(if z == self.n || x == self.n {
            Check::Degenerate
        } else {
            Check::Clear
        })
    }
    fn setup(&self, sigma: u64, work: &mut Work) -> Option<Setup<L>> {
        if !work.take(32) {
            return None;
        }
        let f = self.field;
        let one = f.one;
        let two = f.add(one, one);
        let four = f.add(two, two);
        let five = f.add(four, one);
        let sixteen = f.square(four);
        let s = f.encode(&(BigUint::from(sigma) % &self.n));
        let u = f.sub(f.square(s), five);
        let v = f.mul(four, s);
        let x = f.mul(f.square(u), u);
        let z = f.mul(f.square(v), v);
        let denominator = f.mul(sixteen, f.mul(x, v));
        let divisor = self.divisor(denominator, work)?;
        if divisor > BigUint::one() {
            return Some(if divisor < self.n {
                Setup::Factor(divisor)
            } else {
                Setup::Unusable
            });
        }
        let inverse = f.inverse(denominator)?;
        let t = f.sub(v, u);
        let triple = f.add(f.add(u, u), u);
        let numerator = f.mul(f.mul(f.square(t), t), f.add(triple, v));
        let a24 = f.mul(numerator, inverse);
        // 16*a24*(a24-1) = A^2-4. u,v are already units, so
        // B=u/v^3 is also a unit and this checks nonsingular reduction.
        let delta = f.mul(a24, f.sub(a24, one));
        let divisor = self.divisor(delta, work)?;
        if divisor > BigUint::one() {
            return Some(if divisor < self.n {
                Setup::Factor(divisor)
            } else {
                Setup::Unusable
            });
        }
        Some(Setup::Curve(Point { x, z }, a24))
    }
    fn double(&self, p: Point<L>, a24: Uint<L>, work: &mut Work) -> Option<Point<L>> {
        if !work.take(9) {
            return None;
        }
        let f = self.field;
        let aa = f.square(f.add(p.x, p.z));
        let bb = f.square(f.sub(p.x, p.z));
        let e = f.sub(aa, bb);
        Some(Point {
            x: f.mul(aa, bb),
            z: f.mul(e, f.add(bb, f.mul(a24, e))),
        })
    }
    fn add(
        &self,
        p: Point<L>,
        q: Point<L>,
        difference: Point<L>,
        work: &mut Work,
    ) -> Option<Point<L>> {
        if !work.take(12) {
            return None;
        }
        let f = self.field;
        let a = f.add(p.x, p.z);
        let b = f.sub(p.x, p.z);
        let c = f.add(q.x, q.z);
        let d = f.sub(q.x, q.z);
        let da = f.mul(d, a);
        let cb = f.mul(c, b);
        Some(Point {
            x: f.mul(difference.z, f.square(f.add(da, cb))),
            z: f.mul(difference.x, f.square(f.sub(da, cb))),
        })
    }
    fn ladder_step(
        &self,
        p: Point<L>,
        q: Point<L>,
        difference: Point<L>,
        a24: Uint<L>,
        work: &mut Work,
    ) -> Option<(Point<L>, Point<L>)> {
        if !work.take(19) {
            return None;
        }
        let f = self.field;
        let a = f.add(p.x, p.z);
        let aa = f.square(a);
        let b = f.sub(p.x, p.z);
        let bb = f.square(b);
        let e = f.sub(aa, bb);
        let c = f.add(q.x, q.z);
        let d = f.sub(q.x, q.z);
        let da = f.mul(d, a);
        let cb = f.mul(c, b);
        Some((
            Point {
                x: f.mul(aa, bb),
                z: f.mul(e, f.add(bb, f.mul(a24, e))),
            },
            Point {
                x: f.mul(difference.z, f.square(f.add(da, cb))),
                z: f.mul(difference.x, f.square(f.sub(da, cb))),
            },
        ))
    }
    fn multiply(
        &self,
        p: Point<L>,
        scalar: u64,
        a24: Uint<L>,
        work: &mut Work,
    ) -> Option<Point<L>> {
        if scalar == 0 {
            return Some(Point {
                x: self.field.one,
                z: Uint::ZERO,
            });
        }
        if scalar == 1 {
            return Some(p);
        }
        if scalar == 2 {
            return self.double(p, a24, work);
        }
        let mut low = p;
        let mut high = self.double(p, a24, work)?;
        for bit in (0..63 - scalar.leading_zeros()).rev() {
            if scalar >> bit & 1 == 0 {
                (low, high) = self.ladder_step(low, high, p, a24, work)?;
            } else {
                let (double, sum) = self.ladder_step(high, low, p, a24, work)?;
                low = sum;
                high = double;
            }
        }
        Some(low)
    }
    fn stage_one(
        &self,
        mut p: Point<L>,
        a24: Uint<L>,
        plan: &Plan,
        work: &mut Work,
    ) -> Option<std::result::Result<Point<L>, Check>> {
        let f = self.field;
        let mut product = f.one;
        let mut steps = Vec::with_capacity(STAGE1_BATCH);
        for (i, &(prime, power)) in plan.powers.iter().enumerate() {
            let before = p;
            p = self.multiply(p, power, a24, work)?;
            if !work.take(1) {
                return None;
            }
            product = f.mul(product, p.z);
            steps.push((before, p, prime, power));
            if steps.len() == STAGE1_BATCH || i + 1 == plan.powers.len() {
                let g = self.divisor(product, work)?;
                if g > BigUint::one() {
                    if g < self.n {
                        return Some(Err(Check::Factor(g)));
                    }
                    // Recover a factor hidden by a batch that vanished modulo
                    // both factors. Replay a prime power one prime at a time.
                    for &(before, after, prime, mut power) in &steps {
                        match self.point_check(after, work)? {
                            Check::Factor(g) => return Some(Err(Check::Factor(g))),
                            Check::Clear => continue,
                            Check::Degenerate => (),
                        }
                        let mut retry = before;
                        while power > 1 {
                            retry = self.multiply(retry, u64::from(prime), a24, work)?;
                            power /= u64::from(prime);
                            if let Check::Factor(g) = self.point_check(retry, work)? {
                                return Some(Err(Check::Factor(g)));
                            }
                        }
                    }
                    return Some(Err(Check::Degenerate));
                }
                product = f.one;
                steps.clear();
            }
        }
        match self.point_check(p, work)? {
            Check::Clear => Some(Ok(p)),
            other => Some(Err(other)),
        }
    }
    fn terms_gcd(&self, terms: &[Uint<L>], product: Uint<L>, work: &mut Work) -> Option<Check> {
        let g = self.divisor(product, work)?;
        if g.is_one() {
            return Some(Check::Clear);
        }
        if g < self.n {
            return Some(Check::Factor(g));
        }
        for &term in terms {
            let g = self.divisor(term, work)?;
            if g > BigUint::one() && g < self.n {
                return Some(Check::Factor(g));
            }
        }
        Some(Check::Degenerate)
    }
    fn stage_two(&self, p: Point<L>, a24: Uint<L>, plan: &Plan, work: &mut Work) -> Option<Check> {
        let f = self.field;
        for &prime in &plan.direct {
            let q = self.multiply(p, u64::from(prime), a24, work)?;
            match self.point_check(q, work)? {
                Check::Clear => (),
                other => return Some(other),
            }
        }
        if plan.pairs.is_empty() {
            return Some(Check::Clear);
        }
        let two = self.double(p, a24, work)?;
        match self.point_check(two, work)? {
            Check::Clear => (),
            other => return Some(other),
        }
        let mut babies = [Point {
            x: f.one,
            z: Uint::ZERO,
        }; HALF + 1];
        babies[1] = p;
        let mut previous = p;
        let mut current = self.add(p, two, p, work)?;
        for j in (3..=HALF).step_by(2) {
            babies[j] = current;
            if j < HALF {
                let next = self.add(current, two, previous, work)?;
                previous = current;
                current = next;
            }
        }
        let step = self.multiply(p, u64::from(D), a24, work)?;
        match self.point_check(step, work)? {
            Check::Clear => (),
            other => return Some(other),
        }
        let mut k = plan.pairs[0].0;
        let mut giant = self.multiply(step, u64::from(k), a24, work)?;
        let mut previous = self.multiply(step, u64::from(k - 1), a24, work)?;
        let mut product = f.one;
        let mut terms = Vec::with_capacity(STAGE2_BATCH);
        for (i, &(wanted, j)) in plan.pairs.iter().enumerate() {
            while k < wanted {
                let next = if k == 1 {
                    self.double(giant, a24, work)?
                } else {
                    self.add(giant, step, previous, work)?
                };
                previous = giant;
                giant = next;
                k += 1;
            }
            if !work.take(4) {
                return None;
            }
            let baby = babies[usize::from(j)];
            let term = f.sub(f.mul(giant.x, baby.z), f.mul(baby.x, giant.z));
            product = f.mul(product, term);
            terms.push(term);
            if terms.len() == STAGE2_BATCH || i + 1 == plan.pairs.len() {
                match self.terms_gcd(&terms, product, work)? {
                    Check::Clear => (),
                    other => return Some(other),
                }
                product = f.one;
                terms.clear();
            }
        }
        Some(Check::Clear)
    }
    fn ecm_curve(&self, sigma: u64, plan: &Plan, work: &mut Work) -> Option<BigUint> {
        let (p, a24) = match self.setup(sigma, work)? {
            Setup::Factor(g) => return Some(g),
            Setup::Unusable => return None,
            Setup::Curve(p, a24) => (p, a24),
        };
        let p = match self.stage_one(p, a24, plan, work)? {
            Ok(p) => p,
            Err(Check::Factor(g)) => return Some(g),
            Err(_) => return None,
        };
        match self.stage_two(p, a24, plan, work)? {
            Check::Factor(g) => Some(g),
            _ => None,
        }
    }
    pub(super) fn ecm(
        &self,
        plan: &Plan,
        rng: &mut SplitMix64,
        work: &mut Work,
    ) -> Option<BigUint> {
        for _ in 0..plan.curves {
            if !work.check() {
                break;
            }
            let sigma = 6 + rng.next_u64() % (u64::MAX - 5);
            if let Some(divisor) = self.ecm_curve(sigma, plan, work) {
                return Some(divisor);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
