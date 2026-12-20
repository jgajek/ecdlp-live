//! Fixed-width Montgomery and specialized Crandall coordinate arithmetic.
//! Big integers are used only at the input/output boundary and in reference tests.
use crypto_bigint::{
    modular::runtime_mod::{DynResidue, DynResidueParams},
    Limb, Uint, Word,
};
use num_bigint::BigUint;
use num_traits::Zero;

pub fn integer<const L: usize>(x: Uint<L>) -> BigUint {
    x.to_words().iter().rev().fold(BigUint::zero(), |n, &w| {
        (n << Word::BITS as usize) + BigUint::from(w)
    })
}
pub fn uint<const L: usize>(x: &BigUint) -> Uint<L> {
    assert!(x.bits() <= L as u64 * u64::from(Word::BITS));
    let mut bytes = vec![0u8; L * Limb::BYTES];
    let raw = x.to_bytes_be();
    let start = bytes.len() - raw.len();
    bytes[start..].copy_from_slice(&raw);
    Uint::from_be_slice(&bytes)
}
#[derive(Clone, Copy)]
pub struct Field<const L: usize, const C: u32 = 0> {
    pub modulus: Uint<L>,
    params: DynResidueParams<L>,
    pub one: Uint<L>,
}
impl<const L: usize, const C: u32> Field<L, C> {
    pub fn new(p: &BigUint) -> Self {
        let modulus = uint(p);
        let params = DynResidueParams::new(&modulus);
        if C != 0 {
            assert_eq!(*p, BigUint::from(crandall_modulus::<C>()));
        }
        Self {
            modulus,
            params,
            one: if C == 0 {
                DynResidue::one(params).to_montgomery()
            } else {
                Uint::ONE
            },
        }
    }
    #[inline(always)]
    pub fn add(&self, a: Uint<L>, b: Uint<L>) -> Uint<L> {
        a.add_mod(&b, &self.modulus)
    }
    #[inline(always)]
    pub fn sub(&self, a: Uint<L>, b: Uint<L>) -> Uint<L> {
        a.sub_mod(&b, &self.modulus)
    }
    #[inline(always)]
    pub fn neg(&self, a: Uint<L>) -> Uint<L> {
        a.neg_mod(&self.modulus)
    }
    #[inline(always)]
    pub fn mul(&self, a: Uint<L>, b: Uint<L>) -> Uint<L> {
        if C != 0 {
            return from_u128(crandall_mul::<C>(to_u128(a), to_u128(b)));
        }
        (DynResidue::from_montgomery(a, self.params) * DynResidue::from_montgomery(b, self.params))
            .to_montgomery()
    }
    #[inline(always)]
    pub fn square(&self, a: Uint<L>) -> Uint<L> {
        self.mul(a, a)
    }
    pub fn inverse(&self, a: Uint<L>) -> Option<Uint<L>> {
        if C != 0 {
            return crandall_inverse(to_u128(a), crandall_modulus::<C>()).map(from_u128);
        }
        let (inverse, valid) = DynResidue::from_montgomery(a, self.params).invert();
        bool::from(valid).then_some(inverse.to_montgomery())
    }
    pub fn encode(&self, a: &BigUint) -> Uint<L> {
        if C != 0 {
            return uint(&(a % BigUint::from(crandall_modulus::<C>())));
        }
        DynResidue::new(&uint(a), self.params).to_montgomery()
    }
    pub fn decode(&self, a: Uint<L>) -> BigUint {
        if C != 0 {
            return integer(a);
        }
        integer(DynResidue::from_montgomery(a, self.params).retrieve())
    }
}

// C=0 retains the original Montgomery representation. Nonzero C is a compile-
// time specialization for the seven small Crandall coordinate fields. Scalars
// continue to use Montgomery arithmetic; the two representations never mix.
const fn crandall_offset<const C: u32>() -> u128 {
    match C {
        36 => 5,
        38 => 3213,
        52 => 173,
        54 => 1341,
        64 => 189,
        80 => 65,
        96 => 17,
        _ => panic!("unsupported Crandall field"),
    }
}
const fn crandall_modulus<const C: u32>() -> u128 {
    (1u128 << C) - crandall_offset::<C>()
}
#[inline(always)]
fn to_u128<const L: usize>(a: Uint<L>) -> u128 {
    a.as_words()
        .iter()
        .rev()
        .fold(0u128, |n, &w| (n << Word::BITS) | w as u128)
}
#[inline(always)]
fn from_u128<const L: usize>(mut a: u128) -> Uint<L> {
    let mut words = [0 as Word; L];
    for w in &mut words {
        *w = a as Word;
        a >>= Word::BITS;
    }
    Uint::from_words(words)
}
#[inline(always)]
fn crandall_mul<const C: u32>(a: u128, b: u128) -> u128 {
    let half = (1u128 << (C / 2)) - 1;
    let mask = (1u128 << C) - 1;
    // Inputs are reduced. Explicit bounds on both halves also let the compiler
    // lower every half product to one widening machine multiply (C <= 96).
    let (a0, a1, b0, b1) = (
        a & half,
        (a >> (C / 2)) & half,
        b & half,
        (b >> (C / 2)) & half,
    );
    let lo = a0 * b0;
    let hi = a1 * b1;
    let cross = (a0 + a1) * (b0 + b1) - lo - hi;
    let low = lo + ((cross & half) << (C / 2));
    let high = hi + (cross >> (C / 2)) + (low >> C);
    let t = (low & mask) + crandall_offset::<C>() * high;
    let t = (t & mask) + crandall_offset::<C>() * (t >> C);
    let t = (t & mask) + crandall_offset::<C>() * (t >> C);
    let p = crandall_modulus::<C>();
    if t >= p {
        t - p
    } else {
        t
    }
}
fn crandall_inverse(mut a: u128, m: u128) -> Option<u128> {
    if a == 0 {
        return None;
    }
    let (mut b, mut x, mut y) = (m, 1u128, 0u128);
    while a != 1 && b != 1 {
        if a == 0 || b == 0 {
            return None;
        }
        while a & 1 == 0 {
            a >>= 1;
            x = if x & 1 == 0 { x >> 1 } else { (x + m) >> 1 };
        }
        while b & 1 == 0 {
            b >>= 1;
            y = if y & 1 == 0 { y >> 1 } else { (y + m) >> 1 };
        }
        if a >= b {
            a -= b;
            x = if x >= y { x - y } else { m - (y - x) };
        } else {
            b -= a;
            y = if y >= x { y - x } else { m - (x - y) };
        }
    }
    Some(if a == 1 { x } else { y })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::general::Group;
    use ecdlp_core::{curves::ALL_CURVES, rho::SplitMix64};
    use num_traits::One;
    fn check<const L: usize, const C: u32>(p: &BigUint) {
        let f = Field::<L, C>::new(p);
        let mut rng = SplitMix64::new(42);
        let mut values = vec![
            BigUint::zero(),
            BigUint::one(),
            p - 1u32,
            p - 2u32,
            p / 2u32,
        ];
        if C != 0 {
            let split = BigUint::one() << (C / 2) as usize;
            for value in [&split - 1u32, split.clone(), &split + 1u32, p - &split] {
                values.push(value % p);
            }
        }
        values.extend((0..if C == 0 { 128 } else { 4096 }).map(|_| {
            let bytes: Vec<_> = (0..L * Limb::BYTES / 8)
                .flat_map(|_| rng.next_u64().to_le_bytes())
                .collect();
            BigUint::from_bytes_le(&bytes) % p
        }));
        for a in &values {
            for b in [&values[2], &values[3], &values[4], a] {
                let (x, y) = (f.encode(a), f.encode(b));
                assert_eq!(f.decode(f.mul(x, y)), a * b % p);
                assert_eq!(f.decode(f.add(x, y)), (a + b) % p);
                assert_eq!(f.decode(f.sub(x, y)), (a + p - b) % p);
            }
            assert_eq!(f.inverse(f.encode(a)).map(|n| f.decode(n)), a.modinv(p));
        }
    }
    #[test]
    fn fixed_width_fields_match_big_integer_reference() {
        for spec in ALL_CURVES {
            let group = Group::for_curve(spec.id);
            let n = group.order();
            let p = match group {
                Group::Big(c) => c.p,
                Group::Ed => (BigUint::one() << 255usize) - 19u32,
                Group::Ed448 => ecdlp_core::ed448::field_p(),
                Group::FourQ => ecdlp_core::fourq::field_p(),
                Group::Char3(_) => {
                    unreachable!("core catalog excludes characteristic-three curves")
                }
            };
            for modulus in [p, n] {
                if modulus.bits() > 9 * u64::from(Word::BITS) {
                    continue;
                }
                match modulus.bits().div_ceil(u64::from(Word::BITS)) {
                    1 => check::<1, 0>(&modulus),
                    2 => check::<2, 0>(&modulus),
                    3 => check::<3, 0>(&modulus),
                    4 => check::<4, 0>(&modulus),
                    5 => check::<5, 0>(&modulus),
                    6 => check::<6, 0>(&modulus),
                    7 => check::<7, 0>(&modulus),
                    8 => check::<8, 0>(&modulus),
                    9 => check::<9, 0>(&modulus),
                    _ => panic!("unexpected field width"),
                }
            }
        }
    }
    #[test]
    fn crandall_coordinate_fields_match_independent_big_integers() {
        check::<1, 36>(&BigUint::from(crandall_modulus::<36>()));
        check::<1, 38>(&BigUint::from(crandall_modulus::<38>()));
        check::<1, 52>(&BigUint::from(crandall_modulus::<52>()));
        check::<1, 54>(&BigUint::from(crandall_modulus::<54>()));
        check::<1, 64>(&BigUint::from(crandall_modulus::<64>()));
        check::<2, 80>(&BigUint::from(crandall_modulus::<80>()));
        check::<2, 96>(&BigUint::from(crandall_modulus::<96>()));
    }
}
