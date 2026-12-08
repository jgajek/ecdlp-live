//! Fixed-word exact odd division, low to high. No approximate quotient or
//! floating-point threshold: a zero final carry proves exact divisibility.

pub(super) fn inverse(p: u64) -> u64 {
    assert!(p >= 2);
    if p & 1 == 0 {
        return 0;
    }
    // Every odd p satisfies p*p=1 mod 8. Newton doubles those correct bits.
    let mut inverse = p;
    for _ in 0..5 {
        inverse = inverse.wrapping_mul(2u64.wrapping_sub(p.wrapping_mul(inverse)));
    }
    debug_assert_eq!(p.wrapping_mul(inverse), 1);
    inverse
}

#[inline]
pub(super) fn quotient<const L: usize>(words: [u64; L], p: u64, inverse: u64) -> Option<[u64; L]> {
    debug_assert!(p > 1 && p & 1 == 1);
    debug_assert_eq!(p.wrapping_mul(inverse), 1);
    let mut out = [0; L];
    let mut carry = 0;
    for i in 0..L {
        let digit = words[i].wrapping_sub(carry).wrapping_mul(inverse);
        let product = u128::from(digit) * u128::from(p) + u128::from(carry);
        debug_assert_eq!(product as u64, words[i]);
        out[i] = digit;
        carry = (product >> 64) as u64;
    }
    // p*out = input + carry*2^(64L). Since p>1, every true quotient fits
    // L limbs, and carry=0 is both necessary and sufficient.
    (carry == 0).then_some(out)
}

#[inline]
pub(super) fn quotient128(n: u128, p: u64, inverse: u64) -> Option<u128> {
    if n <= u128::from(u64::MAX) {
        let q = (n as u64).wrapping_mul(inverse);
        (u128::from(q) * u128::from(p) == n).then_some(u128::from(q))
    } else {
        quotient([n as u64, (n >> 64) as u64], p, inverse)
            .map(|q| u128::from(q[0]) | (u128::from(q[1]) << 64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_bigint::BigUint;
    use num_traits::{One, Zero};
    #[test]
    fn inverses_cover_all_small_odd_words_and_full_width_boundaries() {
        for p in (3..65536)
            .step_by(2)
            .chain([u64::MAX, u64::MAX - 2, 999999999989])
        {
            assert_eq!(p.wrapping_mul(inverse(p)), 1);
        }
        assert_eq!(inverse(2), 0);
        assert_eq!(inverse(65536), 0);
    }
    fn check<const L: usize>(words: [u64; L], p: u64) {
        let to_big = |words: [u64; L]| {
            words
                .into_iter()
                .rev()
                .fold(BigUint::zero(), |n, w| (n << 64) + w)
        };
        let n = to_big(words);
        let result = quotient(words, p, inverse(p));
        assert_eq!(result.is_some(), (&n % p).is_zero());
        if let Some(q) = result {
            assert_eq!(to_big(q), &n / p);
        }
    }
    #[test]
    fn carry_certificates_match_independent_big_integer_division() {
        let mut seed = 42u64;
        for p in [3, 5, 17, 65537, 999999999989, u64::MAX] {
            for _ in 0..1000 {
                let words = std::array::from_fn(|_| {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    seed
                });
                check::<3>(words, p);
                check::<2>([words[0], words[1]], p);
                check::<1>([words[0]], p);
                let n = words
                    .into_iter()
                    .rev()
                    .fold(BigUint::zero(), |n, w| (n << 64) + w);
                let divisor = BigUint::from(p);
                let n = &n - &n % &divisor;
                for value in [n.clone(), &n + BigUint::one()] {
                    if value.bits() > 192 {
                        continue;
                    }
                    let mut exact = [0; 3];
                    for (i, w) in value.iter_u64_digits().enumerate() {
                        exact[i] = w;
                    }
                    check(exact, p);
                }
            }
            check([0, 0, 0], p);
            check([u64::MAX; 3], p);
        }
        for p in (3..64).step_by(2) {
            let inv = inverse(p);
            for n in 0..=65535u128 {
                assert_eq!(
                    quotient128(n, p, inv),
                    (n % u128::from(p) == 0).then_some(n / u128::from(p))
                );
            }
        }
    }
}
