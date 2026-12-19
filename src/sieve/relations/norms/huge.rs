//! Five-limb norms for the larger supersingular polynomial fields. The
//! existing two- and three-limb paths remain unchanged for smaller fields.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::sieve::relations) struct Huge([u64; 5]);

impl Ord for Huge {
    fn cmp(&self, other: &Self) -> Cmp {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }
}
impl PartialOrd for Huge {
    fn partial_cmp(&self, other: &Self) -> Option<Cmp> {
        Some(self.cmp(other))
    }
}

impl Huge {
    pub(in crate::sieve::relations) fn from_big(n: &BigUint) -> Option<Self> {
        if n.bits() > 320 {
            return None;
        }
        let mut words = [0; 5];
        for (slot, value) in words.iter_mut().zip(n.iter_u64_digits()) {
            *slot = value;
        }
        Some(Self(words))
    }
    fn coefficient(n: &BigUint) -> [u64; 4] {
        assert!(n.bits() <= 256);
        let mut words = [0; 4];
        for (slot, value) in words.iter_mut().zip(n.iter_u64_digits()) {
            *slot = value;
        }
        words
    }
    fn mul_word(x: [u64; 4], y: u64) -> Self {
        let mut result = [0; 5];
        let mut carry = 0u128;
        for (i, limb) in x.into_iter().enumerate() {
            let product = u128::from(limb) * u128::from(y) + carry;
            result[i] = product as u64;
            carry = product >> 64;
        }
        result[4] = carry as u64;
        Self(result)
    }
    fn add(self, other: Self) -> Self {
        let mut result = [0; 5];
        let mut carry = 0u128;
        for (i, limb) in result.iter_mut().enumerate() {
            let sum = u128::from(self.0[i]) + u128::from(other.0[i]) + carry;
            *limb = sum as u64;
            carry = sum >> 64;
        }
        assert_eq!(carry, 0, "proved five-limb norm bound exceeded");
        Self(result)
    }
    fn sub(self, other: Self) -> Self {
        assert!(self >= other);
        let mut result = [0; 5];
        let mut borrow = false;
        for (i, limb) in result.iter_mut().enumerate() {
            let (value, first) = self.0[i].overflowing_sub(other.0[i]);
            let (value, second) = value.overflowing_sub(u64::from(borrow));
            *limb = value;
            borrow = first || second;
        }
        assert!(!borrow);
        Self(result)
    }
    fn div_rem(self, p: u64) -> (Self, u64) {
        let mut quotient = [0; 5];
        let mut remainder = 0u128;
        for i in (0..5).rev() {
            let dividend = (remainder << 64) | u128::from(self.0[i]);
            quotient[i] = (dividend / u128::from(p)) as u64;
            remainder = dividend % u128::from(p);
        }
        (Self(quotient), remainder as u64)
    }
}

impl Norm for Huge {
    type Form = ([u64; 4], bool, [u64; 4], i128);
    fn prepare(model: &Model) -> Self::Form {
        (
            Self::coefficient(&model.u),
            model.negative_u,
            Self::coefficient(&model.v),
            model.c,
        )
    }
    fn forms(form: &Self::Form, a: i32, b: u32) -> [Self; 2] {
        let (u, negative_u, v, c) = *form;
        let (a, b) = (i64::from(a), i64::from(b));
        let x = i128::from(a * a) + c * i128::from(b * b);
        let y = a * b;
        let left = Self::mul_word(v, x.unsigned_abs() as u64);
        let right = Self::mul_word(u, y.unsigned_abs());
        let same = (x < 0) == ((y >= 0) ^ negative_u);
        let quadratic = if same {
            left.add(right)
        } else if left >= right {
            left.sub(right)
        } else {
            right.sub(left)
        };
        [
            Self::from_u128(i128::from(a).pow(4) as u128 + i128::from(b).pow(4) as u128),
            quadratic,
        ]
    }
    fn from_u128(n: u128) -> Self {
        Self([n as u64, (n >> 64) as u64, 0, 0, 0])
    }
    fn to_u128(self) -> Option<u128> {
        self.0[2..]
            .iter()
            .all(|&x| x == 0)
            .then_some(u128::from(self.0[0]) | (u128::from(self.0[1]) << 64))
    }
    fn big(self) -> BigUint {
        BigUint::new(
            self.0
                .into_iter()
                .flat_map(|n| [n as u32, (n >> 32) as u32])
                .collect(),
        )
    }
    fn remove_two(mut self, odd: bool) -> Self {
        if odd {
            for i in 0..5 {
                self.0[i] = (self.0[i] >> 1) | if i < 4 { self.0[i + 1] << 63 } else { 0 };
            }
        }
        self
    }
    fn divide(self, p: u64) -> (Self, u64) {
        self.div_rem(p)
    }
    fn strip_cached(&mut self, p: u64, inverse: u64) -> u32 {
        if let Some(mut small) = self.to_u128() {
            let count = small.strip_cached(p, inverse);
            *self = Self::from_u128(small);
            return count;
        }
        self.strip(p)
    }
    fn secondary(mut self, tree: &secondary::ProductTree) -> (Self, Vec<(u32, u32)>) {
        if let Some(n) = self.to_u128() {
            let (remaining, factors) = tree.strip(n);
            return (Self::from_u128(remaining), factors);
        }
        let mut factors = Vec::new();
        for p in tree.wide_divisors(&self.big()) {
            let exponent = self.strip(u64::from(p));
            if exponent != 0 {
                factors.push((p, exponent));
            }
        }
        (self, factors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_limb_arithmetic_matches_big_integers() {
        let mut seed = 0x1234_5678_9abc_def0u64;
        let mut random = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            seed
        };
        for _ in 0..1000 {
            let coefficient = [random(), random(), random(), random()];
            let multiplier = random();
            let x = BigUint::new(
                coefficient
                    .into_iter()
                    .flat_map(|n| [n as u32, (n >> 32) as u32])
                    .collect(),
            );
            assert_eq!(
                Huge::mul_word(coefficient, multiplier).big(),
                x * multiplier
            );
            let n = Huge([random(), random(), random(), random(), random()]);
            assert_eq!(Huge::from_big(&n.big()), Some(n));
            for p in [2, 3, 65537, 1_000_000_000_000, u64::MAX] {
                let (q, r) = n.div_rem(p);
                assert_eq!(q.big(), n.big() / p);
                assert_eq!(BigUint::from(r), n.big() % p);
                let mut stripped = n;
                let mut cached = n;
                assert_eq!(
                    stripped.strip(p),
                    cached.strip_cached(p, reciprocal::inverse(p))
                );
                assert_eq!(stripped, cached);
            }
            assert_eq!(n.remove_two(true).big(), n.big() >> 1);
            let m = Huge([random(), random(), random(), random(), random()]);
            let (larger, smaller) = if n >= m { (n, m) } else { (m, n) };
            assert_eq!(larger.sub(smaller).big(), larger.big() - smaller.big());
            let sum = larger.big() + smaller.big();
            if sum.bits() <= 320 {
                assert_eq!(larger.add(smaller).big(), sum);
            }
        }
        assert!(Huge::from_big(&(BigUint::one() << 320)).is_none());
        assert_eq!(std::mem::size_of::<Huge>(), 40);
    }

    #[test]
    fn large_supersingular_forms_match_exact_resultants() {
        for curve in ["ss-320", "ss-384", "ss-512"] {
            let poly = polynomial::Certificate::for_curve(curve).unwrap();
            let fields = poly.polynomials().unwrap();
            let model = Model::new(&fields[1]).unwrap();
            assert_eq!(model.bits(), 320, "{curve}");
            for modulus in [2, 3, 17, 257, 1_000_000_000_000] {
                assert_eq!(
                    model.u_mod(modulus),
                    (&model.u % modulus).to_u64().unwrap(),
                    "{curve} numerator residue"
                );
                assert_eq!(
                    model.v_mod(modulus),
                    (&model.v % modulus).to_u64().unwrap(),
                    "{curve} denominator residue"
                );
            }
            let prepared = Huge::prepare(&model);
            for a in [-1_000_000, -999_999, -1, 0, 1, 999_999, 1_000_000] {
                for b in [0, 1, 999_999, 1_000_000] {
                    let forms = Huge::forms(&prepared, a, b);
                    for side in 0..2 {
                        let exact =
                            polynomial::resultant(&fields[side], &[a.into(), b.into()]).unwrap();
                        assert_eq!(
                            forms[side].big(),
                            *exact.magnitude(),
                            "{curve} {a} {b} {side}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn coefficient_boundary_is_checked_before_five_limb_evaluation() {
        let largest: BigInt = (BigInt::one() << 256) - BigInt::one();
        for signed in [largest.clone(), -largest.clone()] {
            let g = vec![BigInt::one(), signed, BigInt::one()];
            let model = Model::new(&g).unwrap();
            assert_eq!(model.bits(), 320);
            for a in [-1_000_000, 1_000_000] {
                let value = Huge::forms(&Huge::prepare(&model), a, 1_000_000)[1];
                let exact = polynomial::resultant(&g, &[a.into(), 1_000_000.into()]).unwrap();
                assert_eq!(value.big(), *exact.magnitude());
            }
        }
        let beyond = vec![BigInt::one(), largest + 1, BigInt::one()];
        assert!(Model::new(&beyond).is_err());
    }

    #[test]
    fn five_limb_selective_factor_queries_preserve_large_remainders() {
        let primes = [3u32, 5, 7, 11, 65537];
        let tree = secondary::ProductTree::new(
            &primes
                .map(|prime| (prime, 0))
                .into_iter()
                .collect::<Vec<_>>(),
        );
        for n in [
            BigUint::from(3u32).pow(180),
            BigUint::from(65537u32).pow(19),
            BigUint::from(3u32).pow(70) * BigUint::from(5u32).pow(35) * 7u32,
            (BigUint::one() << 319) - BigUint::one(),
        ] {
            let mut expected = n.clone();
            let mut factors = Vec::new();
            for prime in primes {
                let mut exponent = 0;
                while (&expected % prime).is_zero() {
                    expected /= prime;
                    exponent += 1;
                }
                if exponent != 0 {
                    factors.push((prime, exponent));
                }
            }
            let (remaining, mut actual) = Huge::from_big(&n).unwrap().secondary(&tree);
            actual.sort_unstable();
            assert_eq!(remaining.big(), expected);
            assert_eq!(actual, factors);
        }
    }
}
