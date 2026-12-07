//! Fp[v]/(v^4-nu), using a quadratic-over-quadratic Karatsuba tower.
use crate::{fixed::Field, Result};
use crypto_bigint::{Uint, Word};
use num_bigint::BigUint;
use num_traits::{One, Zero};

const LIMBS: usize = 128 / Word::BITS as usize;
pub(super) type Base = Uint<LIMBS>;
pub(super) type Pair = [Base; 2];
pub(super) type Element = [Base; 4];
pub(super) const ZERO: Element = [Uint::ZERO; 4];
pub(super) struct Tower {
    pub p: BigUint,
    pub size: BigUint,
    pub nonresidue: BigUint,
    base: Field<LIMBS>,
    nu: Base,
    frobenius: Element,
}
impl Tower {
    pub fn new(p: &BigUint, nonresidue: &BigUint) -> Result<Self> {
        // A nonsquare nu and p=1 mod 4 prove both tower quadratics
        // irreducible: u²=nu, v²=u. No assumed extension-field basis.
        if p.bits() > 128
            || p % 4u32 != BigUint::one()
            || nonresidue.is_zero()
            || nonresidue >= p
            || nonresidue.modpow(&((p - 1u32) / 2u32), p) != p - 1u32
        {
            return Err("invalid MNT4 binomial tower parameters".into());
        }
        let base = Field::new(p);
        let tau = nonresidue.modpow(&((p - 1u32) / 4u32), p);
        let frobenius = std::array::from_fn(|j| base.encode(&tau.modpow(&BigUint::from(j), p)));
        Ok(Self {
            p: p.clone(),
            size: p.pow(4),
            nonresidue: nonresidue.clone(),
            base,
            nu: base.encode(nonresidue),
            frobenius,
        })
    }
    pub fn one(&self) -> Element {
        [self.base.one, Uint::ZERO, Uint::ZERO, Uint::ZERO]
    }
    pub fn integer(&self, value: &BigUint) -> Element {
        [
            self.base.encode(&(value % &self.p)),
            Uint::ZERO,
            Uint::ZERO,
            Uint::ZERO,
        ]
    }
    pub fn encode(&self, values: &[BigUint; 4]) -> Element {
        values.each_ref().map(|v| self.base.encode(v))
    }
    pub fn decode(&self, value: Element) -> [BigUint; 4] {
        value.map(|v| self.base.decode(v))
    }
    pub fn add(&self, a: Element, b: Element) -> Element {
        std::array::from_fn(|i| self.base.add(a[i], b[i]))
    }
    pub fn sub(&self, a: Element, b: Element) -> Element {
        std::array::from_fn(|i| self.base.sub(a[i], b[i]))
    }
    pub fn neg(&self, a: Element) -> Element {
        a.map(|v| self.base.neg(v))
    }
    pub fn pair_mul(&self, a: Pair, b: Pair) -> Pair {
        let ac = self.base.mul(a[0], b[0]);
        let bd = self.base.mul(a[1], b[1]);
        [
            self.base.add(ac, self.base.mul(self.nu, bd)),
            self.base.sub(
                self.base.sub(
                    self.base
                        .mul(self.base.add(a[0], a[1]), self.base.add(b[0], b[1])),
                    ac,
                ),
                bd,
            ),
        ]
    }
    pub fn pair_u(&self, a: Pair) -> Pair {
        [self.base.mul(self.nu, a[1]), a[0]]
    }
    pub fn scalar(&self, value: &BigUint) -> Base {
        self.base.encode(value)
    }
    pub fn pair_add(&self, a: Pair, b: Pair) -> Pair {
        [self.base.add(a[0], b[0]), self.base.add(a[1], b[1])]
    }
    pub fn pair_sub(&self, a: Pair, b: Pair) -> Pair {
        [self.base.sub(a[0], b[0]), self.base.sub(a[1], b[1])]
    }
    pub fn pair_scale(&self, a: Pair, scalar: Base) -> Pair {
        a.map(|x| self.base.mul(x, scalar))
    }
    pub fn twist(&self, point: (Element, Element)) -> Result<(Pair, Pair)> {
        let (x, y) = point;
        if x[1] != Uint::ZERO || x[3] != Uint::ZERO || y[0] != Uint::ZERO || y[2] != Uint::ZERO {
            return Err("MNT4 point is outside the quadratic twist image".into());
        }
        let inverse = self
            .base
            .inverse(self.nu)
            .ok_or("invalid twist nonresidue")?;
        Ok((
            [x[2], self.base.mul(x[0], inverse)],
            [y[3], self.base.mul(y[1], inverse)],
        ))
    }
    pub fn twist_a(&self, a: &BigUint) -> Result<Pair> {
        let inverse = self
            .base
            .inverse(self.nu)
            .ok_or("invalid twist nonresidue")?;
        Ok([self.base.mul(self.base.encode(a), inverse), Uint::ZERO])
    }
    pub fn mul(&self, a: Element, b: Element) -> Element {
        let ac = self.pair_mul([a[0], a[2]], [b[0], b[2]]);
        let bd = self.pair_mul([a[1], a[3]], [b[1], b[3]]);
        let cross = self.pair_mul(
            [self.base.add(a[0], a[1]), self.base.add(a[2], a[3])],
            [self.base.add(b[0], b[1]), self.base.add(b[2], b[3])],
        );
        let ubd = self.pair_u(bd);
        [
            self.base.add(ac[0], ubd[0]),
            self.base.sub(self.base.sub(cross[0], ac[0]), bd[0]),
            self.base.add(ac[1], ubd[1]),
            self.base.sub(self.base.sub(cross[1], ac[1]), bd[1]),
        ]
    }
    pub fn pow(&self, a: Element, exponent: &BigUint) -> Element {
        let mut out = self.one();
        for bit in (0..exponent.bits()).rev() {
            out = self.mul(out, out);
            if exponent.bit(bit) {
                out = self.mul(out, a);
            }
        }
        out
    }
    pub fn inverse(&self, a: Element) -> Result<Element> {
        let aa = self.pair_mul([a[0], a[2]], [a[0], a[2]]);
        let bb = self.pair_u(self.pair_mul([a[1], a[3]], [a[1], a[3]]));
        let d = [self.base.sub(aa[0], bb[0]), self.base.sub(aa[1], bb[1])];
        let norm = self.base.sub(
            self.base.square(d[0]),
            self.base.mul(self.nu, self.base.square(d[1])),
        );
        let inverse = self
            .base
            .inverse(norm)
            .ok_or("zero MNT4 field denominator")?;
        let di = [
            self.base.mul(d[0], inverse),
            self.base.neg(self.base.mul(d[1], inverse)),
        ];
        let even = self.pair_mul([a[0], a[2]], di);
        let odd = self.pair_mul([a[1], a[3]], di);
        Ok([
            even[0],
            self.base.neg(odd[0]),
            even[1],
            self.base.neg(odd[1]),
        ])
    }
    pub fn frobenius(&self, a: Element) -> Element {
        std::array::from_fn(|i| self.base.mul(a[i], self.frobenius[i]))
    }
    pub fn sqrt(&self, a: Element) -> Result<Option<Element>> {
        if a == ZERO {
            return Ok(Some(a));
        }
        let half = (&self.size - 1u32) / 2u32;
        if self.pow(a, &half) != self.one() {
            return Ok(None);
        }
        let mut q = &self.size - 1u32;
        let mut m = 0u32;
        while !q.bit(0) {
            q >>= 1;
            m += 1;
        }
        let mut z = ZERO;
        z[1] = self.base.one;
        // Check the chosen tower generator rather than assuming it is a nonsquare.
        if self.pow(z, &half) != self.neg(self.one()) {
            return Err("MNT4 square-root nonresidue failed".into());
        }
        let mut c = self.pow(z, &q);
        let mut t = self.pow(a, &q);
        let mut r = self.pow(a, &((&q + 1u32) / 2u32));
        while t != self.one() {
            let (mut i, mut v) = (0, t);
            while v != self.one() && i < m {
                v = self.mul(v, v);
                i += 1;
            }
            if i >= m {
                return Err("invalid MNT4 square-root state".into());
            }
            let b = self.pow(c, &(BigUint::one() << (m - i - 1)));
            r = self.mul(r, b);
            c = self.mul(b, b);
            t = self.mul(t, c);
            m = i;
        }
        if self.mul(r, r) != a {
            return Err("MNT4 square-root residual failed".into());
        }
        let negative = self.neg(r);
        Ok(Some(if self.decode(negative) < self.decode(r) {
            negative
        } else {
            r
        }))
    }
}
