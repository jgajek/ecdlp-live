//! Bounded two-stage Pollard p-1. The first stage uses the prime powers in
//! lcm(1..=B1); the second tests one additional prime through B2. Every GCD
//! and returned divisor is exact, including recovery from a batched GCD of N.
use super::*;

const BATCH: usize = 64;

impl<const L: usize> Arithmetic<L> {
    fn pminus1_power(&self, base: Uint<L>, exponent: u64, work: &mut Work) -> Option<Uint<L>> {
        let mut value = self.field.one;
        for bit in (0..(u64::BITS - exponent.leading_zeros())).rev() {
            if !work.take(1) {
                return None;
            }
            value = self.field.square(value);
            if exponent & (1u64 << bit) != 0 {
                if !work.take(1) {
                    return None;
                }
                value = self.field.mul(value, base);
            }
        }
        Some(value)
    }

    fn pminus1_gcd(&self, residue: Uint<L>, work: &mut Work) -> Option<BigUint> {
        if !work.take(1) {
            return None;
        }
        // Multiplication by the Montgomery radix is invertible modulo odd N.
        Some(gcd(fixed::integer(residue), self.n.clone()))
    }

    fn pminus1_base(&self, base: u64, plan: &ecm::Plan, work: &mut Work) -> Option<BigUint> {
        let f = self.field;
        let mut value = f.encode(&(BigUint::from(base) % &self.n));
        let mut start = value;
        for (index, &(_, prime_power)) in plan.powers.iter().enumerate() {
            value = self.pminus1_power(value, prime_power, work)?;
            if (index + 1) % BATCH != 0 && index + 1 != plan.powers.len() {
                continue;
            }
            let divisor = self.pminus1_gcd(f.sub(value, f.one), work)?;
            if divisor > BigUint::one() {
                if divisor < self.n {
                    return Some(divisor);
                }
                // Both factors may have reached one in this block. Replay its
                // intermediate states before abandoning this base.
                for &(_, power) in &plan.powers[index + 1 - (index % BATCH + 1)..=index] {
                    start = self.pminus1_power(start, power, work)?;
                    let divisor = self.pminus1_gcd(f.sub(start, f.one), work)?;
                    if divisor > BigUint::one() && divisor < self.n {
                        return Some(divisor);
                    }
                }
                return None;
            }
            start = value;
        }

        // If p-1 has exactly one prime factor in (B1,B2], one of these
        // residues reaches one modulo p. Reuse the previous prime's power.
        let mut previous = 0u32;
        let mut power = f.one;
        let mut product = f.one;
        let mut block = Vec::with_capacity(BATCH);
        let mut gap_powers = BTreeMap::new();
        for (index, &prime) in plan.stage2.iter().enumerate() {
            let gap = prime - previous;
            let step = if let Some(&cached) = gap_powers.get(&gap) {
                cached
            } else {
                let computed = self.pminus1_power(value, u64::from(gap), work)?;
                gap_powers.insert(gap, computed);
                computed
            };
            if !work.take(1) {
                return None;
            }
            power = f.mul(power, step);
            previous = prime;
            let difference = f.sub(power, f.one);
            if !work.take(1) {
                return None;
            }
            product = f.mul(product, difference);
            block.push(difference);
            if block.len() != BATCH && index + 1 != plan.stage2.len() {
                continue;
            }
            let divisor = self.pminus1_gcd(product, work)?;
            if divisor > BigUint::one() {
                if divisor < self.n {
                    return Some(divisor);
                }
                for residue in block.drain(..) {
                    let divisor = self.pminus1_gcd(residue, work)?;
                    if divisor > BigUint::one() && divisor < self.n {
                        return Some(divisor);
                    }
                }
                return None;
            }
            product = f.one;
            block.clear();
        }
        None
    }

    pub(super) fn pminus1(
        &self,
        plan: &ecm::Plan,
        work: &mut Work,
        bases: usize,
    ) -> Option<BigUint> {
        for base in [2u64, 3, 5].into_iter().take(bases) {
            if !work.check() {
                return None;
            }
            if !work.take(1) {
                return None;
            }
            let base_gcd = gcd(BigUint::from(base), self.n.clone());
            if base_gcd > BigUint::one() && base_gcd < self.n {
                return Some(base_gcd);
            }
            if let Some(divisor) = self.pminus1_base(base, plan, work) {
                return Some(divisor);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(n: u64, b1: u32, b2: u32, limit: u64) -> (Option<BigUint>, Work) {
        let arithmetic = Arithmetic::<1>::new(&BigUint::from(n));
        let plan = ecm::Plan::new(b1, b2, 1).unwrap();
        let mut work = Work::new(limit, 10, Arc::new(AtomicBool::new(false)));
        let factor = arithmetic.pminus1(&plan, &mut work, 1);
        (factor, work)
    }

    #[test]
    fn stage_one_and_stage_two_return_exact_proper_divisors() {
        let (factor, _) = split(61 * 1019, 5, 5, 100000);
        assert_eq!(factor, Some(BigUint::from(61u32)));
        let (factor, _) = split(211 * 1009, 5, 11, 100000);
        assert_eq!(factor, Some(BigUint::from(211u32)));
        // No factor for this base with the second stage disabled.
        let (factor, _) = split(211 * 1009, 5, 5, 100000);
        assert_eq!(factor, None);
    }

    #[test]
    fn batched_full_gcd_replays_intermediate_residues() {
        let (factor, _) = split(13 * 31, 5, 5, 100000);
        assert_eq!(factor, Some(BigUint::from(13u32)));
        let (factor, _) = split(211 * 661, 5, 11, 100000);
        assert_eq!(factor, Some(BigUint::from(211u32)));
    }

    #[test]
    fn fixed_width_wide_composite_splits_with_default_bounds() {
        // p-1 = 2^7 * 3^5 * 5^4 * 7^3 * 11^2, all below B1=2000.
        let prime = BigUint::from(806_818_320_001u64);
        assert!(prime64_reference(&prime));
        let other = (BigUint::one() << 89usize) - 1u32;
        let n = &prime * &other;
        let arithmetic = Arithmetic::<3>::new(&n);
        let plan = ecm::Plan::new(2000, 20000, 1).unwrap();
        let mut work = Work::new(100000, 10, Arc::new(AtomicBool::new(false)));
        assert_eq!(arithmetic.pminus1(&plan, &mut work, 1), Some(prime));
        assert!(work.used <= work.limit);
    }

    #[test]
    fn work_limits_and_cancellation_stop_without_reporting_a_factor() {
        let (factor, work) = split(211 * 1009, 5, 11, 1);
        assert_eq!(factor, None);
        assert_eq!(work.reason, Some("work-limit"));
        let arithmetic = Arithmetic::<1>::new(&BigUint::from(211 * 1009u64));
        let plan = ecm::Plan::new(5, 11, 1).unwrap();
        let stop = Arc::new(AtomicBool::new(true));
        let mut work = Work::new(100000, 10, stop);
        assert_eq!(arithmetic.pminus1(&plan, &mut work, 1), None);
        assert_eq!(work.reason, Some("interrupted"));
    }
}
