//! Denominator-eliminated modified Tate pairing for the site's two
//! characteristic-three supersingular curves.
//!
//! This exact reference path uses the projective group operations and the
//! sparse tower line evaluator. It establishes a checked target-group map
//! before a specialized eta pairing and finite-field logarithm are added.

use super::{pairing_field::Tower, scalar_mul, Field, Jacobian, Parameters, Point};
use crate::Result;
use num_bigint::BigUint;
use num_traits::{One, Zero};

fn doubling_line(current: Jacobian, target: Point, p: &Parameters) -> Tower {
    let z2 = current.z.square(p);
    let z3 = z2.mul(current.z, p);
    let z4 = z2.square(p);
    let z6 = z3.square(p);
    let a = current.y.mul(z3, p);
    let b = z6;
    let c = current.x.mul(z4, p).sub(current.y.square(p), p);
    Tower::line(a, b, c, target, p)
}

fn addition_line(current: Jacobian, base: Point, target: Point, p: &Parameters) -> Tower {
    let z2 = current.z.square(p);
    let z3 = z2.mul(current.z, p);
    let u = base.x.mul(z2, p).sub(current.x, p);
    let v = base.y.mul(z3, p).sub(current.y, p);
    if u.is_zero() && v.is_zero() {
        return doubling_line(current, target, p);
    }
    let a = u.mul(z3, p);
    let b = v.mul(z2, p);
    let c = v.mul(current.x, p).sub(u.mul(current.y, p), p);
    Tower::line(a, b, c, target, p)
}

fn final_exponent(value: Tower, order: &BigUint, q: &BigUint, p: &Parameters) -> Result<Tower> {
    let q3 = q.pow(3);
    let hard_numerator = &q3 + BigUint::one();
    if &hard_numerator % order != BigUint::zero() {
        return Err("pairing order does not divide q^3+1".into());
    }
    let hard_exponent = hard_numerator / order;
    // q^3 fixes rho and sends sigma to -sigma. Thus the easy part of the
    // final exponent (q^3-1) is one conjugation and one exact inversion.
    let easy = value
        .conjugate_sigma(p)
        .mul(value.inverse(p).ok_or("noninvertible Miller value")?, p);
    Ok(easy.pow(&hard_exponent, p))
}

/// Reduced Tate pairing e_r(P, psi(Q)) in the order-r subgroup of F_(3^(6m)).
/// Vertical Miller denominators lie in F_(3^(3m)) and are killed by the
/// final exponent. Every line is multiplied by a base-field scalar only;
/// that scalar is also killed by the final exponent.
pub(super) fn reduced_tate(base: Point, target: Point, p: &Parameters) -> Result<Tower> {
    if p.m.is_multiple_of(2) || p.m.is_multiple_of(3) || !matches!(p.b, 1 | 2) {
        return Err("unsupported characteristic-three pairing parameters".into());
    }
    let order = p.order();
    if order <= BigUint::from(2u8)
        || !base.on_curve(p)
        || !target.on_curve(p)
        || scalar_mul(base, &order, p).is_some()
        || scalar_mul(target, &order, p).is_some()
    {
        return Err("pairing input is not in the declared prime-order subgroup".into());
    }
    let q = p.field_size();
    if (&q * &q - &q + BigUint::one()) % &order != BigUint::zero() {
        return Err("pairing subgroup does not have embedding degree six".into());
    }
    let mut current = Jacobian::from_affine(base);
    let mut accumulator = Tower::base(Field::small(1));
    for bit in order.to_str_radix(2).bytes().skip(1) {
        if current.z.is_zero() {
            return Err("premature Miller identity".into());
        }
        let line = doubling_line(current, target, p);
        accumulator = accumulator.square(p).mul(line, p);
        current = current.double(p);
        if bit == b'1' {
            if current.z.is_zero() {
                return Err("premature Miller identity".into());
            }
            let line = addition_line(current, base, target, p);
            accumulator = accumulator.mul(line, p);
            current = current.add(Jacobian::from_affine(base), p);
        }
    }
    if !current.z.is_zero() || accumulator == Tower::ZERO {
        return Err("Miller loop failed its order or nonzero invariant".into());
    }
    final_exponent(accumulator, &order, &q, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    // E(F_3): y^2=x^3-x+1 has seven points and embedding degree six.
    const SMALL: Parameters = Parameters {
        id: "char3-pairing-fixture",
        m: 1,
        k: 0,
        c1: 0,
        c0: 0,
        b: 1,
        order_hex: "07",
        cofactor: 1,
        generator_x_hex: "00",
        generator_y_hex: "01",
        coord_bytes: 1,
        scalar_bytes: 1,
        h2c_len: 1,
        dst: "",
    };

    #[test]
    fn small_pairing_is_nondegenerate_and_bilinear() {
        let p = &SMALL;
        let generator = p.generator();
        let one = Tower::base(Field::small(1));
        let fundamental = reduced_tate(generator, generator, p).unwrap();
        assert_ne!(fundamental, one);
        assert_eq!(fundamental.pow(&p.order(), p), one);
        for a in 1u8..7 {
            for b in 1u8..7 {
                let left = scalar_mul(generator, &BigUint::from(a), p).unwrap();
                let right = scalar_mul(generator, &BigUint::from(b), p).unwrap();
                let actual = reduced_tate(left, right, p).unwrap();
                let expected = fundamental.pow(&BigUint::from(u16::from(a) * u16::from(b)), p);
                assert_eq!(actual, expected, "a={a}, b={b}");
            }
        }
    }

    #[test]
    fn conjugate_final_exponent_matches_direct_power_at_all_widths() {
        for p in [
            &SMALL,
            super::super::parameters("char3-97").unwrap(),
            super::super::parameters("char3-163").unwrap(),
        ] {
            let value = Tower::rho()
                .add(Tower::sigma(), p)
                .add(Tower::base(Field::small(1)), p);
            let q = p.field_size();
            let order = p.order();
            let direct_exponent = (q.pow(6) - BigUint::one()) / &order;
            assert_eq!(
                final_exponent(value, &order, &q, p).unwrap(),
                value.pow(&direct_exponent, p)
            );
        }
    }

    #[test]
    fn official_generator_pairings_have_the_declared_target_order() {
        for id in ["char3-97", "char3-163"] {
            let p = super::super::parameters(id).unwrap();
            let generator = p.generator();
            let value = reduced_tate(generator, generator, p).unwrap();
            let one = Tower::base(Field::small(1));
            assert_ne!(value, one, "{id}");
            assert_eq!(value.pow(&p.order(), p), one, "{id}");
            let twice = scalar_mul(generator, &BigUint::from(2u8), p).unwrap();
            let thrice = scalar_mul(generator, &BigUint::from(3u8), p).unwrap();
            assert_eq!(
                reduced_tate(twice, generator, p).unwrap(),
                value.square(p),
                "{id}"
            );
            assert_eq!(
                reduced_tate(generator, thrice, p).unwrap(),
                value.pow(&BigUint::from(3u8), p),
                "{id}"
            );
        }
    }

    #[test]
    fn signed_december_19_targets_map_into_the_expected_field_subgroups() {
        let randomness =
            hex::decode("cd2699b6572d689ed3abc7a93e95479da23c9d4de51a3ad272fb80af4b237d56")
                .unwrap();
        let randomness: [u8; 32] = randomness.try_into().unwrap();
        for id in ["char3-97", "char3-163"] {
            let p = super::super::parameters(id).unwrap();
            let target = p.target(34945012, &randomness).unwrap().0;
            let value = reduced_tate(p.generator(), target, p).unwrap();
            let one = Tower::base(Field::small(1));
            assert_ne!(value, one, "{id}");
            assert_eq!(value.pow(&p.order(), p), one, "{id}");
        }
    }
}
