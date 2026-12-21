//! Tower field for the characteristic-three supersingular pairing.
//!
//! For both challenge degrees, the extension is
//! `F_(3^m)[rho,sigma]/(rho^3-rho-b, sigma^2+1)`. The base degree is odd
//! and coprime to three, so these two polynomials define extensions of
//! degrees three and two. This module does not yet implement the pairing or
//! a finite-field discrete logarithm.

use super::{Field, Parameters, Point};
use num_bigint::BigUint;
use num_traits::{One, Zero};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cubic([Field; 3]);

impl Cubic {
    const ZERO: Self = Self([Field::ZERO; 3]);

    fn base(value: Field) -> Self {
        Self([value, Field::ZERO, Field::ZERO])
    }

    fn rho() -> Self {
        Self([Field::ZERO, Field::small(1), Field::ZERO])
    }

    fn add(self, rhs: Self, p: &Parameters) -> Self {
        Self(std::array::from_fn(|i| self.0[i].add(rhs.0[i], p)))
    }

    fn sub(self, rhs: Self, p: &Parameters) -> Self {
        Self(std::array::from_fn(|i| self.0[i].sub(rhs.0[i], p)))
    }

    fn neg(self, p: &Parameters) -> Self {
        Self(std::array::from_fn(|i| self.0[i].neg(p)))
    }

    fn mul(self, rhs: Self, p: &Parameters) -> Self {
        // Degree-two Karatsuba convolution: six base-field products instead
        // of nine. Interpolation uses only additions, so it is valid in
        // characteristic three. Reduce rho^3=rho+b and rho^4=rho^2+b*rho.
        let [a0, a1, a2] = self.0;
        let [b0, b1, b2] = rhs.0;
        let p0 = a0.mul(b0, p);
        let p1 = a1.mul(b1, p);
        let p2 = a2.mul(b2, p);
        let p01 = a0.add(a1, p).mul(b0.add(b1, p), p);
        let p12 = a1.add(a2, p).mul(b1.add(b2, p), p);
        let p02 = a0.add(a2, p).mul(b0.add(b2, p), p);
        let c1 = p01.sub(p0, p).sub(p1, p);
        let c2 = p02.sub(p0, p).sub(p2, p).add(p1, p);
        let c3 = p12.sub(p1, p).sub(p2, p);
        let bc3 = if p.b == 1 { c3 } else { c3.neg(p) };
        let bp2 = if p.b == 1 { p2 } else { p2.neg(p) };
        Self([p0.add(bc3, p), c1.add(c3, p).add(bp2, p), c2.add(p2, p)])
    }

    fn inverse(self, p: &Parameters) -> Option<Self> {
        if self == Self::ZERO {
            return None;
        }
        // First column of the adjugate of multiplication by self in
        // (1,rho,rho^2). Its determinant is a nonzero base-field norm.
        let [a0, a1, a2] = self.0;
        let ba1 = if p.b == 1 { a1 } else { a1.neg(p) };
        let ba2 = if p.b == 1 { a2 } else { a2.neg(p) };
        let m11 = a0.add(a2, p);
        let m12 = a1.add(ba2, p);
        let c0 = m11.square(p).sub(m12.mul(a1, p), p);
        let c1 = m12.mul(a2, p).sub(a1.mul(m11, p), p);
        let c2 = a1.square(p).sub(m11.mul(a2, p), p);
        let det = a0.mul(c0, p).add(ba2.mul(c1, p), p).add(ba1.mul(c2, p), p);
        let inverse_det = det.inverse(p)?;
        Some(Self([
            c0.mul(inverse_det, p),
            c1.mul(inverse_det, p),
            c2.mul(inverse_det, p),
        ]))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tower {
    pub(super) real: Cubic,
    pub(super) imag: Cubic,
}

impl Tower {
    pub(super) const ZERO: Self = Self {
        real: Cubic::ZERO,
        imag: Cubic::ZERO,
    };

    pub(super) fn base(value: Field) -> Self {
        Self {
            real: Cubic::base(value),
            imag: Cubic::ZERO,
        }
    }

    pub(super) fn rho() -> Self {
        Self {
            real: Cubic::rho(),
            imag: Cubic::ZERO,
        }
    }

    pub(super) fn sigma() -> Self {
        Self {
            real: Cubic::ZERO,
            imag: Cubic::base(Field::small(1)),
        }
    }

    pub(super) fn add(self, rhs: Self, p: &Parameters) -> Self {
        Self {
            real: self.real.add(rhs.real, p),
            imag: self.imag.add(rhs.imag, p),
        }
    }

    pub(super) fn neg(self, p: &Parameters) -> Self {
        Self {
            real: self.real.neg(p),
            imag: self.imag.neg(p),
        }
    }

    pub(super) fn sub(self, rhs: Self, p: &Parameters) -> Self {
        self.add(rhs.neg(p), p)
    }

    pub(super) fn mul(self, rhs: Self, p: &Parameters) -> Self {
        // Quadratic Karatsuba: three cubic products rather than four.
        let ac = self.real.mul(rhs.real, p);
        let bd = self.imag.mul(rhs.imag, p);
        let cross = self
            .real
            .add(self.imag, p)
            .mul(rhs.real.add(rhs.imag, p), p)
            .sub(ac, p)
            .sub(bd, p);
        Self {
            real: ac.sub(bd, p),
            imag: cross,
        }
    }

    pub(super) fn square(self, p: &Parameters) -> Self {
        self.mul(self, p)
    }

    pub(super) fn conjugate_sigma(self, p: &Parameters) -> Self {
        Self {
            real: self.real,
            imag: self.imag.neg(p),
        }
    }

    pub(super) fn inverse(self, p: &Parameters) -> Option<Self> {
        if self == Self::ZERO {
            return None;
        }
        let norm = self
            .real
            .mul(self.real, p)
            .add(self.imag.mul(self.imag, p), p);
        let inverse_norm = norm.inverse(p)?;
        Some(Self {
            real: self.real.mul(inverse_norm, p),
            imag: self.imag.neg(p).mul(inverse_norm, p),
        })
    }

    pub(super) fn pow(self, exponent: &BigUint, p: &Parameters) -> Self {
        let mut exponent = exponent.clone();
        let mut base = self;
        let mut result = Self::base(Field::small(1));
        while !exponent.is_zero() {
            if (&exponent & BigUint::one()) == BigUint::one() {
                result = result.mul(base, p);
            }
            exponent >>= 1;
            if !exponent.is_zero() {
                base = base.square(p);
            }
        }
        result
    }

    /// Evaluate A*y - B*x + C at psi(Q)=(rho-x_Q, sigma*y_Q).
    /// Only three of the six tower coefficients are nonzero.
    pub(super) fn line(a: Field, b: Field, c: Field, target: Point, p: &Parameters) -> Self {
        Self {
            real: Cubic([b.mul(target.x, p).add(c, p), b.neg(p), Field::ZERO]),
            imag: Cubic([a.mul(target.y, p), Field::ZERO, Field::ZERO]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TowerPoint {
    pub(super) x: Tower,
    pub(super) y: Tower,
}

impl TowerPoint {
    pub(super) fn on_curve(self, p: &Parameters) -> bool {
        let x2 = self.x.square(p);
        self.y.square(p)
            == x2
                .mul(self.x, p)
                .sub(self.x, p)
                .add(Tower::base(Field::small(p.b)), p)
    }
}

/// The supersingular distortion map takes an F_(3^m) point outside the base
/// subgroup, allowing a nondegenerate pairing with a second base-field point.
pub(super) fn distort(point: Point, p: &Parameters) -> TowerPoint {
    TowerPoint {
        x: Tower::rho().sub(Tower::base(point.x), p),
        y: Tower::sigma().mul(Tower::base(point.y), p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_bigint::BigUint;

    fn next_field(seed: &mut u64, p: &Parameters) -> Field {
        let mut trits = [0; super::super::MAX_DEGREE];
        for trit in trits.iter_mut().take(p.m) {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *trit = (*seed % 3) as u8;
        }
        Field(trits)
    }

    fn next_tower(seed: &mut u64, p: &Parameters) -> Tower {
        Tower {
            real: Cubic(std::array::from_fn(|_| next_field(seed, p))),
            imag: Cubic(std::array::from_fn(|_| next_field(seed, p))),
        }
    }

    fn reference_product(left: Tower, right: Tower, p: &Parameters) -> Tower {
        // Independent six-basis convolution. Reduce rho powers from a fixed
        // table, then reduce sigma^2=-1; the implementation uses nested
        // cubic multiplication and quadratic Karatsuba instead.
        let mut result = [[Field::ZERO; 3]; 2];
        let l = [left.real.0, left.imag.0];
        let r = [right.real.0, right.imag.0];
        let rho_reduction = [[1u8, 0, 0], [0, 1, 0], [0, 0, 1], [p.b, 1, 0], [0, p.b, 1]];
        for (ls, l_poly) in l.iter().enumerate() {
            for (rs, r_poly) in r.iter().enumerate() {
                for (lr, l_coeff) in l_poly.iter().enumerate() {
                    for (rr, r_coeff) in r_poly.iter().enumerate() {
                        let product = l_coeff.mul(*r_coeff, p);
                        let sigma_sign = if ls + rs == 2 { 2 } else { 1 };
                        let target_sigma = (ls + rs) % 2;
                        for (degree, &coefficient) in rho_reduction[lr + rr].iter().enumerate() {
                            let factor = (coefficient * sigma_sign) % 3;
                            let term = match factor {
                                0 => continue,
                                1 => product,
                                2 => product.neg(p),
                                _ => unreachable!(),
                            };
                            result[target_sigma][degree] =
                                result[target_sigma][degree].add(term, p);
                        }
                    }
                }
            }
        }
        Tower {
            real: Cubic(result[0]),
            imag: Cubic(result[1]),
        }
    }

    fn samples(p: &Parameters) -> [Tower; 3] {
        let point = p.generator();
        [
            Tower::base(point.x).add(Tower::rho(), p),
            Tower::base(point.y).add(Tower::sigma(), p),
            Tower::rho()
                .mul(Tower::sigma(), p)
                .add(Tower::base(Field::small(2)), p),
        ]
    }

    #[test]
    fn tower_defining_relations_and_ring_laws_hold_on_both_challenges() {
        for id in ["char3-97", "char3-163"] {
            let p = super::super::parameters(id).unwrap();
            let one = Tower::base(Field::small(1));
            let rho = Tower::rho();
            let sigma = Tower::sigma();
            assert_eq!(
                rho.square(p).mul(rho, p),
                rho.add(Tower::base(Field::small(p.b)), p)
            );
            assert_eq!(sigma.square(p), one.neg(p));
            assert_eq!(rho.mul(sigma, p), sigma.mul(rho, p));
            let [a, b, c] = samples(p);
            assert_eq!(a.mul(b, p), b.mul(a, p));
            assert_eq!(a.mul(b, p).mul(c, p), a.mul(b.mul(c, p), p));
            assert_eq!(a.mul(b.add(c, p), p), a.mul(b, p).add(a.mul(c, p), p));
            assert_eq!(a.mul(one, p), a);
            assert_eq!(a.add(Tower::ZERO, p), a);
        }
    }

    #[test]
    fn full_width_products_match_independent_six_basis_convolution() {
        for id in ["char3-97", "char3-163"] {
            let p = super::super::parameters(id).unwrap();
            let mut seed = 0x895d_a5ce_62e7_62fdu64;
            for _ in 0..16 {
                let left = next_tower(&mut seed, p);
                let right = next_tower(&mut seed, p);
                assert_eq!(left.mul(right, p), reference_product(left, right, p));
            }
        }
    }

    #[test]
    fn sparse_line_matches_direct_distorted_point_evaluation() {
        for id in ["char3-97", "char3-163"] {
            let p = super::super::parameters(id).unwrap();
            let point = p.generator();
            let target = distort(point, p);
            let a = point.x;
            let b = point.y;
            let c = a.add(b, p);
            let direct = target
                .y
                .mul(Tower::base(a), p)
                .sub(target.x.mul(Tower::base(b), p), p)
                .add(Tower::base(c), p);
            assert_eq!(Tower::line(a, b, c, point, p), direct);
        }
    }

    #[test]
    fn tower_inverses_reconstruct_one_at_both_full_widths() {
        for id in ["char3-97", "char3-163"] {
            let p = super::super::parameters(id).unwrap();
            let mut seed = 0x9584_0c56_5730_3133u64;
            let one = Tower::base(Field::small(1));
            assert_eq!(Tower::ZERO.inverse(p), None);
            for _ in 0..12 {
                let value = next_tower(&mut seed, p);
                let inverse = value.inverse(p).unwrap();
                assert_eq!(value.mul(inverse, p), one);
                assert_eq!(inverse.mul(value, p), one);
            }
        }
    }

    #[test]
    fn distortion_maps_real_curve_points_to_extension_curve() {
        for id in ["char3-97", "char3-163"] {
            let p = super::super::parameters(id).unwrap();
            let generator = p.generator();
            for scalar in [1u32, 2, 3, 7, 19] {
                let point = super::super::scalar_mul(generator, &BigUint::from(scalar), p).unwrap();
                assert!(point.on_curve(p));
                let distorted = distort(point, p);
                assert!(distorted.on_curve(p), "{id}: {scalar}");
                assert_ne!(distorted.x.real.0[1], Field::ZERO);
                assert_eq!(distorted.y.real, Cubic::ZERO);
            }
        }
    }
}
