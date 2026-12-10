//! Batched affine FourQ additions for the generic CPU rho walk.
//!
//! The pinned core uses complete extended coordinates, then inverts one GF(p²)
//! element for each output. We form the equivalent affine sums and invert all
//! 128 denominators in a 64-walk batch with one Montgomery batch inversion.

use super::{Point, Walk};
use ecdlp_core::fourq::{self, Fp2};
use num_bigint::BigUint;
use num_traits::{One, Zero};
use std::sync::OnceLock;

struct Context {
    p: BigUint,
    d: Fp2,
}

fn context() -> &'static Context {
    static CONTEXT: OnceLock<Context> = OnceLock::new();
    CONTEXT.get_or_init(|| Context {
        p: fourq::field_p(),
        d: fourq::param_d(),
    })
}

fn fp_add(a: &BigUint, b: &BigUint, p: &BigUint) -> BigUint {
    let sum = a + b;
    if sum >= *p {
        sum - p
    } else {
        sum
    }
}

fn fp_sub(a: &BigUint, b: &BigUint, p: &BigUint) -> BigUint {
    if a >= b {
        a - b
    } else {
        p + a - b
    }
}

fn fp_mul(a: &BigUint, b: &BigUint, p: &BigUint) -> BigUint {
    // p = 2^127 - 1; operands are always canonical residues.
    let product = a * b;
    let folded = (&product & p) + (product >> 127usize);
    if folded >= *p {
        folded - p
    } else {
        folded
    }
}

fn f2_one() -> Fp2 {
    (BigUint::one(), BigUint::zero())
}

fn f2_zero(a: &Fp2) -> bool {
    a.0.is_zero() && a.1.is_zero()
}

fn f2_add(a: &Fp2, b: &Fp2, p: &BigUint) -> Fp2 {
    (fp_add(&a.0, &b.0, p), fp_add(&a.1, &b.1, p))
}

fn f2_sub(a: &Fp2, b: &Fp2, p: &BigUint) -> Fp2 {
    (fp_sub(&a.0, &b.0, p), fp_sub(&a.1, &b.1, p))
}

fn f2_mul(a: &Fp2, b: &Fp2, p: &BigUint) -> Fp2 {
    // Karatsuba uses three base-field products instead of four.
    let aa = fp_mul(&a.0, &b.0, p);
    let bb = fp_mul(&a.1, &b.1, p);
    let cross = fp_mul(&fp_add(&a.0, &a.1, p), &fp_add(&b.0, &b.1, p), p);
    (fp_sub(&aa, &bb, p), fp_sub(&fp_sub(&cross, &aa, p), &bb, p))
}

fn f2_inv(a: &Fp2, p: &BigUint) -> Option<Fp2> {
    let norm = fp_add(&fp_mul(&a.0, &a.0, p), &fp_mul(&a.1, &a.1, p), p);
    let inverse = norm.modinv(p)?;
    let imag = fp_mul(&a.1, &inverse, p);
    Some((
        fp_mul(&a.0, &inverse, p),
        fp_sub(&BigUint::zero(), &imag, p),
    ))
}

struct Step {
    numerator_x: Fp2,
    numerator_y: Fp2,
    denominator_x: Fp2,
    denominator_y: Fp2,
    fallback: bool,
}

pub(super) fn add(walks: &[Walk], table: &[Walk], indices: &[usize]) -> Vec<Point> {
    assert_eq!(walks.len(), indices.len());
    if walks.is_empty() {
        return Vec::new();
    }
    let Context { p, d } = context();
    let one = f2_one();
    let mut steps = Vec::with_capacity(walks.len());
    let mut factors = Vec::with_capacity(walks.len() * 2);
    let mut prefixes = Vec::with_capacity(walks.len() * 2);
    let mut product = one.clone();
    for (walk, &index) in walks.iter().zip(indices) {
        let (Point::FourQ((x1, y1)), Point::FourQ((x2, y2))) = (&walk.q, &table[index].q) else {
            unreachable!("FourQ batch must contain FourQ points")
        };
        let xx = f2_mul(x1, x2, p);
        let yy = f2_mul(y1, y2, p);
        let numerator_x = f2_add(&f2_mul(x1, y2, p), &f2_mul(y1, x2, p), p);
        let numerator_y = f2_add(&yy, &xx, p); // a = -1
        let t = f2_mul(d, &f2_mul(&xx, &yy, p), p);
        let denominator_x = f2_add(&one, &t, p);
        let denominator_y = f2_sub(&one, &t, p);
        let fallback = f2_zero(&denominator_x) || f2_zero(&denominator_y);
        for denominator in [&denominator_x, &denominator_y] {
            let factor = if f2_zero(denominator) {
                one.clone()
            } else {
                denominator.clone()
            };
            product = f2_mul(&product, &factor, p);
            prefixes.push(product.clone());
            factors.push(factor);
        }
        steps.push(Step {
            numerator_x,
            numerator_y,
            denominator_x,
            denominator_y,
            fallback,
        });
    }

    let mut inverse = f2_inv(&product, p).expect("nonzero FourQ batch product");
    let mut inverted = vec![one.clone(); factors.len()];
    for index in (0..factors.len()).rev() {
        let previous = if index == 0 {
            &one
        } else {
            &prefixes[index - 1]
        };
        inverted[index] = f2_mul(&inverse, previous, p);
        inverse = f2_mul(&inverse, &factors[index], p);
    }

    steps
        .into_iter()
        .enumerate()
        .map(|(index, step)| {
            if step.fallback {
                let (Point::FourQ(a), Point::FourQ(b)) =
                    (&walks[index].q, &table[indices[index]].q)
                else {
                    unreachable!()
                };
                return Point::FourQ(fourq::fourq_add(a, b));
            }
            debug_assert!(!f2_zero(&step.denominator_x));
            debug_assert!(!f2_zero(&step.denominator_y));
            Point::FourQ((
                f2_mul(&step.numerator_x, &inverted[2 * index], p),
                f2_mul(&step.numerator_y, &inverted[2 * index + 1], p),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mersenne_field_operations_match_modular_reference_at_boundaries() {
        let p = &context().p;
        for a in [BigUint::zero(), BigUint::one(), p - 2u32, p - 1u32] {
            for b in [BigUint::zero(), BigUint::one(), p - 2u32, p - 1u32] {
                assert_eq!(fp_add(&a, &b, p), (&a + &b) % p);
                assert_eq!(fp_sub(&a, &b, p), (&a + p - &b) % p);
                assert_eq!(fp_mul(&a, &b, p), (&a * &b) % p);
            }
        }
    }

    #[test]
    fn fourq_batch_matches_pinned_core_on_generator_multiples() {
        let g = fourq::basepoint();
        let mut points = vec![g.clone()];
        for _ in 0..31 {
            points.push(fourq::fourq_add(points.last().unwrap(), &g));
        }
        let make_walk = |q| Walk {
            q: Point::FourQ(q),
            a: BigUint::zero(),
            b: BigUint::zero(),
            steps: 0,
            selector: 0,
        };
        let table: Vec<_> = points.iter().rev().cloned().map(make_walk).collect();
        let walks: Vec<_> = points.iter().cloned().map(make_walk).collect();
        let indices: Vec<_> = (0..points.len()).collect();
        let actual = add(&walks, &table, &indices);
        for (index, point) in actual.into_iter().enumerate() {
            let Point::FourQ(point) = point else {
                unreachable!()
            };
            assert_eq!(point, fourq::fourq_add(&points[index], &points[31 - index]));
        }
    }
}
