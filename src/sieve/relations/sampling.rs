//! Exact rational strips near a real zero of the quadratic norm. The only
//! square root is at setup; grid positions use a bounded integer multiply.
use super::*;

const SCALE: i128 = 1 << 32;

#[derive(Default)]
pub(super) struct Plan {
    slope: i128,
}
impl Plan {
    pub fn new(job: &Manifest, model: &norms::Model) -> Result<Self> {
        if !job.quadratic_root {
            return Ok(Self::default());
        }
        let basis = job.special_q.as_ref().map_or([[1, 0], [0, 1]], |q| q.basis);
        let v = BigInt::from(model.v);
        let u = BigInt::from_biguint(
            if model.negative_u {
                num_bigint::Sign::Minus
            } else {
                num_bigint::Sign::Plus
            },
            model.u.into(),
        );
        let [[a, b], [c, d]] = basis.map(|v| v.map(BigInt::from));
        let c0 = BigInt::from(model.c);
        let aa = &v * (&a * &a + &c0 * &b * &b) - &u * &a * &b;
        let bb = BigInt::from(2) * &v * (&a * &c + &c0 * &b * &d) - &u * (&a * &d + &b * &c);
        let cc = &v * (&c * &c + &c0 * &d * &d) - &u * &c * &d;
        let delta = &bb * &bb - BigInt::from(4) * &aa * cc;
        if aa.is_zero() || delta.sign() != num_bigint::Sign::Plus {
            return Err(
                "quadratic-root sampling requires a nondegenerate real quadratic norm".into(),
            );
        }
        let sign: i32 = if aa.sign() == num_bigint::Sign::Minus {
            -1
        } else {
            1
        };
        let linear = -bb * sign;
        let denominator = aa * BigInt::from(2 * sign);
        let radicand = delta.magnitude() * BigUint::from(SCALE as u128).pow(2);
        let floor = radicand.sqrt();
        // Pick the root with smaller absolute value, plus at an exact tie.
        // ceil(sqrt) on the minus branch makes the rational floor exact even
        // when the denominator divides the integer part of the numerator.
        let radical = if linear.sign() != num_bigint::Sign::Plus {
            BigInt::from(floor)
        } else {
            let ceil = &floor + u32::from(&floor * &floor != radicand);
            -BigInt::from(ceil)
        };
        let numerator = linear * BigInt::from(SCALE) + radical;
        let mut slope = &numerator / &denominator;
        if numerator.sign() == num_bigint::Sign::Minus && !(&numerator % &denominator).is_zero() {
            slope -= 1;
        }
        let slope = slope
            .to_i128()
            .ok_or("quadratic-root slope exceeds native coordinate bounds")?;
        let end = slope
            .checked_mul(i128::from(job.b_max))
            .ok_or("quadratic-root slope overflow")?;
        if end.div_euclid(SCALE).unsigned_abs() + u128::from(job.radius) > i32::MAX as u128 {
            return Err("quadratic-root strip exceeds native lattice coordinates".into());
        }
        // center(j)=slope*j/SCALE-e, 0<=e<1. This conservative rational
        // envelope proves BOTH physical coefficients for the entire strip,
        // including every intermediate j and every rounding discontinuity.
        for (&x, &y) in basis[0].iter().zip(&basis[1]) {
            let x = BigInt::from(x);
            let y = BigInt::from(y);
            let linear = (&x * BigInt::from(slope) + y * BigInt::from(SCALE))
                .magnitude()
                .clone();
            let bound = (linear * job.b_max + BigUint::from((SCALE - 1) as u128))
                / BigUint::from(SCALE as u128)
                + x.magnitude() * BigUint::from(u64::from(job.radius) + 1);
            if bound > 1_000_000u32.into() {
                return Err("quadratic-root transformed coefficients exceed one million; reduce --radius/--b-max".into());
            }
        }
        Ok(Self { slope })
    }
    pub fn shift(&self, j: u32) -> i32 {
        // Whole-grid bounds were proved at setup.
        (self.slope * i128::from(j)).div_euclid(SCALE) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn exact_floor(job: &Manifest, model: &norms::Model, plan: &Plan) {
        let basis = job.special_q.as_ref().map_or([[1, 0], [0, 1]], |q| q.basis);
        // Obtain the transformed coefficients by evaluating the independent
        // generic resultant rather than repeating the collector's expansion.
        let u = BigInt::from(model.u) * if model.negative_u { -1 } else { 1 };
        let polynomial = vec![BigInt::from(model.v) * model.c, u, BigInt::from(model.v)];
        let value = |i: i64, j: i64| {
            polynomial::resultant(
                &polynomial,
                &[
                    (basis[0][0] * i + basis[1][0] * j).into(),
                    (basis[0][1] * i + basis[1][1] * j).into(),
                ],
            )
            .unwrap()
        };
        let a = value(1, 0);
        let c = value(0, 1);
        let b = value(1, 1) - &a - &c;
        let delta = &b * &b - BigInt::from(4) * &a * c;
        let sign: i32 = if a.sign() == num_bigint::Sign::Minus {
            -1
        } else {
            1
        };
        let linear = -b * sign;
        let den = a * BigInt::from(2 * sign);
        let radicand = delta * BigInt::from(SCALE).pow(2);
        let z = &den * BigInt::from(plan.slope) - &linear * BigInt::from(SCALE);
        let root_ge = |x: &BigInt| {
            if linear.sign() != num_bigint::Sign::Plus {
                x.sign() != num_bigint::Sign::Plus || x * x <= radicand
            } else {
                x.sign() != num_bigint::Sign::Plus && x * x >= radicand
            }
        };
        let root_lt = |x: &BigInt| {
            if linear.sign() != num_bigint::Sign::Plus {
                x.sign() == num_bigint::Sign::Plus && x * x > radicand
            } else {
                x.sign() == num_bigint::Sign::Plus || x * x < radicand
            }
        };
        assert!(root_ge(&z));
        assert!(root_lt(&(z + den)));
        for j in 1..=job.b_max {
            let center = plan.shift(j);
            assert_eq!(
                i128::from(center),
                (plan.slope * i128::from(j)).div_euclid(SCALE)
            );
            for i in [center - job.radius as i32, center + job.radius as i32] {
                for (&x, &y) in basis[0].iter().zip(&basis[1]) {
                    let x = x * i64::from(i) + y * i64::from(j);
                    assert!(x.unsigned_abs() <= 1_000_000);
                }
            }
        }
    }
    #[test]
    fn exact_root_floors_and_coordinate_envelopes_cover_signed_and_wide_fields() {
        let mut job = super::super::tests::job("ss-36", 257);
        job.quadratic_root = true;
        job.radius = 4;
        job.b_max = 16;
        for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
            let fields = polynomial::Certificate::for_curve(curve)
                .unwrap()
                .polynomials()
                .unwrap();
            let model = norms::Model::new(&fields[1]).unwrap();
            for ideal in [
                None,
                Some(lattice::Plan::new(1, 101, 37).unwrap()),
                Some(lattice::Plan::new(1, 113, 112).unwrap()),
            ] {
                job.special_q = ideal;
                let plan = Plan::new(&job, &model).unwrap();
                exact_floor(&job, &model, &plan);
            }
        }
        job.special_q = None;
        for u in -12..=12 {
            for c in [-1, 1] {
                if c == 1 && u * u <= 4 {
                    continue;
                }
                let model = norms::Model::new(&[c.into(), u.into(), 1.into()]).unwrap();
                let plan = Plan::new(&job, &model).unwrap();
                exact_floor(&job, &model, &plan);
            }
        }
    }
    #[test]
    fn default_is_zero_shift_and_invalid_geometry_is_refused() {
        let mut job = super::super::tests::job("ss-128", 257);
        let fields = job.polynomial().polynomials().unwrap();
        let model = norms::Model::new(&fields[1]).unwrap();
        let plan = Plan::new(&job, &model).unwrap();
        assert_eq!(plan.shift(1000000), 0);
        job.quadratic_root = true;
        job.radius = 1000000;
        job.b_max = 1000000;
        assert!(Plan::new(&job, &model).is_err());
        job.radius = 4;
        job.b_max = 16;
        let complex = norms::Model::new(&[1.into(), 1.into(), 1.into()]).unwrap();
        assert!(Plan::new(&job, &complex).is_err());
    }
}
