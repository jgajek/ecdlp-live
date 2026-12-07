//! Signed ate Miller loop on the quadratic twist, with Jacobian coordinates.
use super::*;
use field::{Base, Pair};

#[derive(Clone, Copy)]
struct Jacobian {
    x: Pair,
    y: Pair,
    z: Pair,
}
impl Jacobian {
    fn infinity() -> Self {
        Self {
            x: [Base::ZERO; 2],
            y: [Base::ZERO; 2],
            z: [Base::ZERO; 2],
        }
    }
}
struct Miller<'a> {
    f: &'a Tower,
    a: Pair,
    px: Base,
    py: Base,
}
fn naf(value: &BigUint) -> Vec<i8> {
    let mut value = value.clone();
    let mut digits = Vec::new();
    while !value.is_zero() {
        let digit = if !value.bit(0) {
            0
        } else if value.bit(1) {
            -1
        } else {
            1
        };
        if digit == 1 {
            value -= 1u32;
        } else if digit == -1 {
            value += 1u32;
        }
        digits.push(digit);
        value >>= 1;
    }
    digits
}
impl Miller<'_> {
    // Scaling each line by an Fp²* factor preserves its reduced value.
    // x=u*x', y=u*v*y' imply l(P)=py+v*(u*(m*x'-y')-m*px).
    fn line(&self, k: Pair, constant: Pair, slope: Pair) -> Element {
        let even = self.f.pair_scale(k, self.py);
        let odd = self
            .f
            .pair_sub(self.f.pair_u(constant), self.f.pair_scale(slope, self.px));
        [even[0], odd[0], even[1], odd[1]]
    }
    fn double(&self, q: Jacobian) -> (Jacobian, Element) {
        let f = self.f;
        if q.z == [Base::ZERO; 2] || q.y == [Base::ZERO; 2] {
            return (Jacobian::infinity(), f.one());
        }
        let xx = f.pair_mul(q.x, q.x);
        let yy = f.pair_mul(q.y, q.y);
        let yyyy = f.pair_mul(yy, yy);
        let zz = f.pair_mul(q.z, q.z);
        let xyy = f.pair_mul(q.x, yy);
        let d = f.pair_add(f.pair_add(xyy, xyy), f.pair_add(xyy, xyy));
        let e = f.pair_add(
            f.pair_add(xx, f.pair_add(xx, xx)),
            f.pair_mul(self.a, f.pair_mul(zz, zz)),
        );
        let x = f.pair_sub(f.pair_mul(e, e), f.pair_add(d, d));
        let twice = f.pair_add(yyyy, yyyy);
        let four = f.pair_add(twice, twice);
        let eight = f.pair_add(four, four);
        let y = f.pair_sub(f.pair_mul(e, f.pair_sub(d, x)), eight);
        let yz = f.pair_mul(q.y, q.z);
        let z = f.pair_add(yz, yz);
        // k=2YZ³, k*m=E Z², k*(m*x'-y')=E X-2Y².
        let line = self.line(
            f.pair_mul(z, zz),
            f.pair_sub(f.pair_mul(e, q.x), f.pair_add(yy, yy)),
            f.pair_mul(e, zz),
        );
        (Jacobian { x, y, z }, line)
    }
    fn add(&self, q: Jacobian, r: (Pair, Pair)) -> (Jacobian, Element) {
        let f = self.f;
        if q.z == [Base::ZERO; 2] {
            return (
                Jacobian {
                    x: r.0,
                    y: r.1,
                    z: [f.one()[0], Base::ZERO],
                },
                f.one(),
            );
        }
        let zz = f.pair_mul(q.z, q.z);
        let zzz = f.pair_mul(zz, q.z);
        let h = f.pair_sub(f.pair_mul(r.0, zz), q.x);
        let rr = f.pair_sub(f.pair_mul(r.1, zzz), q.y);
        if h == [Base::ZERO; 2] {
            return if rr == [Base::ZERO; 2] {
                self.double(q)
            } else {
                (Jacobian::infinity(), f.one())
            };
        }
        let hh = f.pair_mul(h, h);
        let hhh = f.pair_mul(h, hh);
        let v = f.pair_mul(q.x, hh);
        let x = f.pair_sub(f.pair_sub(f.pair_mul(rr, rr), hhh), f.pair_add(v, v));
        let y = f.pair_sub(f.pair_mul(rr, f.pair_sub(v, x)), f.pair_mul(q.y, hhh));
        let z = f.pair_mul(q.z, h);
        // k=H Z³, k*m=R Z², k*(m*x'-y')=R X-H Y.
        let line = self.line(
            f.pair_mul(h, zzz),
            f.pair_sub(f.pair_mul(rr, q.x), f.pair_mul(h, q.y)),
            f.pair_mul(rr, zz),
        );
        (Jacobian { x, y, z }, line)
    }
}
impl Tate {
    pub(super) fn ate(&self, point: &Point) -> Result<Option<Element>> {
        if matches!(point, Point::Big(BigPoint::Inf)) {
            return Ok(None);
        }
        self.group.validate(point)?;
        let Point::Big(BigPoint::Affine(px, py)) = point else {
            return Err("MNT4 Weierstrass input required".into());
        };
        let f = &self.field;
        if self.n <= f.p {
            return Err("signed MNT4 ate family requires negative T".into());
        }
        let m = &self.n - &f.p;
        if &m * &m + 1u32 != self.n || &m * &m + 1u32 - &m != f.p {
            return Err("invalid MNT4 ate family identities".into());
        }
        let evaluation = self.evaluation.ok_or("missing MNT4 G2 point")?;
        let q = f.twist(evaluation)?;
        let context = Miller {
            f,
            a: f.twist_a(&self.a)?,
            px: f.scalar(px),
            py: f.scalar(py),
        };
        let mut current = Jacobian {
            x: q.0,
            y: q.1,
            z: [f.one()[0], Base::ZERO],
        };
        let mut value = f.one();
        let digits = naf(&m);
        if digits.last() != Some(&1) {
            return Err("invalid MNT4 ate recoding".into());
        }
        let negative_q = (q.0, f.pair_sub([Base::ZERO; 2], q.1));
        // A -1 digit also contributes f_-1,Q=1/v_Q. Its vertical factor
        // lies in Fp²*, so the easy final exponent annihilates it.
        for digit in digits.iter().rev().skip(1) {
            let (next, line) = context.double(current);
            value = f.mul(f.mul(value, value), line);
            current = next;
            if *digit != 0 {
                let (next, line) = context.add(current, if *digit == 1 { q } else { negative_q });
                value = f.mul(value, line);
                current = next;
            }
        }
        let expected = f.twist(
            self.neg4(self.frobenius4(Some(evaluation)))
                .ok_or("identity ate endpoint")?,
        )?;
        let zz = f.pair_mul(current.z, current.z);
        let zzz = f.pair_mul(zz, current.z);
        if current.z == [Base::ZERO; 2]
            || current.x != f.pair_mul(expected.0, zz)
            || current.y != f.pair_mul(expected.1, zzz)
            || value == ZERO
        {
            return Err("MNT4 signed ate Frobenius endpoint or Miller residual failed".into());
        }
        // f_-m,Q=1/(f_m,Q*v_[m]Q). The vertical belongs to Fp²*,
        // so final exponentiation annihilates it. Frobenius² inverts μ_r.
        let easy = f.mul(f.frobenius(f.frobenius(value)), f.inverse(value)?);
        let positive = f.pow(easy, &((&f.p * &f.p + 1u32) / &self.n));
        let result = f.frobenius(f.frobenius(positive));
        if result == f.one() || f.pow(result, &self.n) != f.one() {
            return Err("degenerate MNT4 ate pairing".into());
        }
        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn affine(t: &Tate, q: Jacobian) -> Point4 {
        if q.z == [Base::ZERO; 2] {
            return None;
        }
        let f = &t.field;
        let embed = |p: Pair| [p[0], Base::ZERO, p[1], Base::ZERO];
        let inverse = f.inverse(embed(q.z)).unwrap();
        let ii = f.mul(inverse, inverse);
        let x = f.mul(embed(q.x), ii);
        let y = f.mul(embed(q.y), f.mul(ii, inverse));
        Some((
            f.mul([Base::ZERO, Base::ZERO, f.one()[0], Base::ZERO], x),
            f.mul([Base::ZERO, Base::ZERO, Base::ZERO, f.one()[0]], y),
        ))
    }
    fn reference_line(t: &Tate, q: Point4, r: Point4, p: (Element, Element)) -> Element {
        let (Some((x, y)), Some((u, v))) = (q, r) else {
            return t.field.one();
        };
        let f = &t.field;
        if x == u && f.add(y, v) == ZERO {
            return f.sub(p.0, x);
        }
        let (num, den) = if x == u {
            (
                f.add(f.mul(f.integer(&3u32.into()), f.mul(x, x)), f.integer(&t.a)),
                f.add(y, y),
            )
        } else {
            (f.sub(v, y), f.sub(u, x))
        };
        let slope = f.mul(num, f.inverse(den).unwrap());
        f.sub(f.sub(p.1, y), f.mul(slope, f.sub(p.0, x)))
    }
    #[test]
    fn twist_projective_group_and_lines_match_affine_reference_after_rescaling_and_exceptions() {
        let t = Tate::new().unwrap();
        let f = &t.field;
        let Point::Big(BigPoint::Affine(px, py)) = t.group.generator() else {
            panic!()
        };
        let evaluation = (f.integer(&px), f.integer(&py));
        let context = Miller {
            f,
            a: f.twist_a(&t.a).unwrap(),
            px: f.scalar(&px),
            py: f.scalar(&py),
        };
        let base = t.evaluation;
        let r = f.twist(base.unwrap()).unwrap();
        let inputs = [1u32.into(), 2u32.into(), 17u32.into(), &t.n - 1u32];
        for (i, k) in inputs.iter().enumerate() {
            let point = t.scale4(base, k).unwrap();
            let twist = f.twist(point.unwrap()).unwrap();
            let z = [
                f.scalar(&BigUint::from(17 * i + 3)),
                f.scalar(&BigUint::from(31 * i + 1)),
            ];
            let zz = f.pair_mul(z, z);
            let zzz = f.pair_mul(zz, z);
            let q = Jacobian {
                x: f.pair_mul(twist.0, zz),
                y: f.pair_mul(twist.1, zzz),
                z,
            };
            for (actual_line, actual_point, other) in [
                {
                    let (q, l) = context.double(q);
                    (l, q, point)
                },
                {
                    let (q, l) = context.add(q, r);
                    (l, q, base)
                },
            ] {
                assert_eq!(affine(&t, actual_point), t.add4(point, other).unwrap());
                let reference = reference_line(&t, point, other, evaluation);
                let ratio = f.mul(actual_line, f.inverse(reference).unwrap());
                assert_eq!(f.frobenius(f.frobenius(ratio)), ratio);
                assert_ne!(ratio, ZERO);
            }
        }
        let (q, line) = context.add(Jacobian::infinity(), r);
        assert_eq!(affine(&t, q), base);
        assert_eq!(line, f.one());
        assert!(affine(&t, context.double(Jacobian::infinity()).0).is_none());
    }
    #[test]
    fn signed_digits_reconstruct_integers_with_nonadjacent_nonzero_terms() {
        let mut values: Vec<BigUint> = (0..10000u32).map(BigUint::from).collect();
        for bit in [63usize, 64, 125, 126, 127, 128] {
            let power = BigUint::one() << bit;
            values.extend([&power - 1u32, power.clone(), power + 1u32]);
        }
        for value in values {
            let digits = naf(&value);
            let reconstructed: BigInt = digits
                .iter()
                .enumerate()
                .map(|(i, d)| BigInt::from(*d) << i)
                .sum();
            assert_eq!(reconstructed, BigInt::from(value));
            assert!(digits.windows(2).all(|w| w[0] == 0 || w[1] == 0));
        }
    }
    #[test]
    fn projective_twist_ate_matches_independent_negative_miller_and_is_bilinear() {
        let t = Tate::new().unwrap();
        let f = &t.field;
        let g = t.group.generator();
        let expected = [
            "31a26b8cdf1c30202f8a926ee708d2f6",
            "5622dad4fdba996e868b7d27a067287",
            "59f3e221574a076f411b312394b45e6",
            "55cb0e3beeedc94b706dd879718a207",
        ]
        .map(|s| BigUint::parse_bytes(s.as_bytes(), 16).unwrap());
        let base = t.ate(&g).unwrap().unwrap();
        assert_eq!(f.decode(base), expected);
        for k in [2u32, 17, 123456789] {
            assert_eq!(
                t.ate(&t.group.scale(&g, &k.into())).unwrap(),
                Some(f.pow(base, &k.into()))
            );
        }
        let mut other = Tate::parameters(Some(f.nonresidue.clone())).unwrap();
        other.evaluation = t.scale4(t.evaluation, &17u32.into()).unwrap();
        other.validate_evaluation(other.evaluation).unwrap();
        assert_eq!(other.ate(&g).unwrap(), Some(f.pow(base, &17u32.into())));
        assert_eq!(t.ate(&Point::Big(BigPoint::Inf)).unwrap(), None);
        // Cross-check the fixed instance against the original forward Tate normalization.
        let exponent = &t.n - &f.p + 1u32;
        assert_eq!(f.pow(base, &exponent), t.apply(&g, false).unwrap().unwrap());
    }
}
