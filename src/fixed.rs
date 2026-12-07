//! Allocation-free fixed-width Montgomery arithmetic for native search kernels.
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
pub struct Field<const L: usize> {
    pub modulus: Uint<L>,
    params: DynResidueParams<L>,
    pub one: Uint<L>,
}
impl<const L: usize> Field<L> {
    pub fn new(p: &BigUint) -> Self {
        let modulus = uint(p);
        let params = DynResidueParams::new(&modulus);
        Self {
            modulus,
            params,
            one: DynResidue::one(params).to_montgomery(),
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
        (DynResidue::from_montgomery(a, self.params) * DynResidue::from_montgomery(b, self.params))
            .to_montgomery()
    }
    #[inline(always)]
    pub fn square(&self, a: Uint<L>) -> Uint<L> {
        self.mul(a, a)
    }
    pub fn inverse(&self, a: Uint<L>) -> Option<Uint<L>> {
        let (inverse, valid) = DynResidue::from_montgomery(a, self.params).invert();
        bool::from(valid).then_some(inverse.to_montgomery())
    }
    pub fn encode(&self, a: &BigUint) -> Uint<L> {
        DynResidue::new(&uint(a), self.params).to_montgomery()
    }
    pub fn decode(&self, a: Uint<L>) -> BigUint {
        integer(DynResidue::from_montgomery(a, self.params).retrieve())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::general::Group;
    use ecdlp_core::{curves::ALL_CURVES, rho::SplitMix64};
    use num_traits::One;
    fn check<const L: usize>(p: &BigUint) {
        let f = Field::<L>::new(p);
        let mut rng = SplitMix64::new(42);
        let mut values = vec![
            BigUint::zero(),
            BigUint::one(),
            p - 1u32,
            p - 2u32,
            p / 2u32,
        ];
        values.extend((0..128).map(|_| {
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
            };
            for modulus in [p, n] {
                match modulus.bits().div_ceil(u64::from(Word::BITS)) {
                    1 => check::<1>(&modulus),
                    2 => check::<2>(&modulus),
                    3 => check::<3>(&modulus),
                    4 => check::<4>(&modulus),
                    6 => check::<6>(&modulus),
                    _ => panic!("unexpected field width"),
                }
            }
        }
    }
}
