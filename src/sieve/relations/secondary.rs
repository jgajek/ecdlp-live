//! Exact small-prime extraction for the rare survivors of first-side sieving.
//! Products contain each ordinary prime once; repeated powers are divided from
//! the original norm after locating its prime divisors. No smoothness heuristic
//! or probabilistic primality result can accept a relation here.
use super::*;
use std::cell::Cell;

pub(super) struct ProductTree {
    primes: Vec<u32>,
    products: Vec<Vec<BigUint>>,
    queries: Cell<u64>,
}
impl ProductTree {
    pub fn new(entries: &[(u32, u32)]) -> Self {
        let mut primes: Vec<_> = entries.iter().map(|e| e.0).collect();
        primes.sort_unstable();
        primes.dedup();
        let mut products = vec![primes
            .iter()
            .copied()
            .map(BigUint::from)
            .collect::<Vec<_>>()];
        while products.last().unwrap().len() > 1 {
            let next = products
                .last()
                .unwrap()
                .chunks(2)
                .map(|pair| {
                    if pair.len() == 2 {
                        &pair[0] * &pair[1]
                    } else {
                        pair[0].clone()
                    }
                })
                .collect();
            products.push(next);
        }
        Self {
            primes,
            products,
            queries: Cell::new(0),
        }
    }
    fn locate(&self, level: usize, index: usize, value: u128, out: &mut Vec<u32>) {
        let remainder = (&self.products[level][index] % BigUint::from(value))
            .to_u128()
            .unwrap();
        let common = gcd(value, remainder);
        if common == 1 {
            return;
        }
        if level == 0 {
            out.push(self.primes[index]);
        } else {
            self.locate(level - 1, 2 * index, common, out);
            if 2 * index + 1 < self.products[level - 1].len() {
                self.locate(level - 1, 2 * index + 1, common, out);
            }
        }
    }
    pub fn strip(&self, mut value: u128) -> (u128, Vec<(u32, u32)>) {
        self.queries.set(self.queries.get() + 1);
        if value <= 1 || self.primes.is_empty() {
            return (value, Vec::new());
        }
        let mut divisors = Vec::new();
        self.locate(self.products.len() - 1, 0, value, &mut divisors);
        let mut factors = Vec::with_capacity(divisors.len());
        for prime in divisors {
            let mut exponent = 0;
            while value.is_multiple_of(u128::from(prime)) {
                value /= u128::from(prime);
                exponent += 1;
            }
            factors.push((prime, exponent));
        }
        (value, factors)
    }
    fn locate_wide(&self, level: usize, index: usize, value: &BigUint, out: &mut Vec<u32>) {
        if let Some(value) = value.to_u128() {
            self.locate(level, index, value, out);
            return;
        }
        let mut a = value.clone();
        let mut b = &self.products[level][index] % value;
        while !b.is_zero() {
            let r = &a % &b;
            a = b;
            b = r;
        }
        if a.is_one() {
            return;
        }
        if level == 0 {
            out.push(self.primes[index]);
        } else {
            self.locate_wide(level - 1, 2 * index, &a, out);
            if 2 * index + 1 < self.products[level - 1].len() {
                self.locate_wide(level - 1, 2 * index + 1, &a, out);
            }
        }
    }
    pub fn wide_divisors(&self, value: &BigUint) -> Vec<u32> {
        self.queries.set(self.queries.get() + 1);
        let mut out = Vec::new();
        if !self.primes.is_empty() && value > &BigUint::one() {
            self.locate_wide(self.products.len() - 1, 0, value, &mut out);
        }
        out
    }
    pub fn statistics(&self) -> serde_json::Value {
        serde_json::json!({"ordinary_primes":self.primes.len(),"product_bits":self.products.iter().flatten().map(BigUint::bits).sum::<u64>(),"survivor_queries":self.queries.get()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn products_match_complete_trial_division_with_powers_and_full_width_norms() {
        let primes = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 65537];
        let entries: Vec<_> = primes.iter().flat_map(|&q| [(q, 0), (q, 1)]).collect();
        let tree = ProductTree::new(&entries);
        let mut values: Vec<u128> = (0..10000).collect();
        values.extend([
            u128::MAX,
            (1u128 << 127) - 1,
            1u128 << 127,
            3u128.pow(80),
            65537u128.pow(7),
        ]);
        for value in values {
            let mut expected = value;
            let mut factors = Vec::new();
            if expected != 0 {
                for prime in primes {
                    let mut exponent = 0;
                    while expected.is_multiple_of(u128::from(prime)) {
                        expected /= u128::from(prime);
                        exponent += 1;
                    }
                    if exponent != 0 {
                        factors.push((prime, exponent));
                    }
                }
            }
            assert_eq!(tree.strip(value), (expected, factors));
        }
        assert_eq!(ProductTree::new(&[]).strip(100), (100, Vec::new()));
    }
}
