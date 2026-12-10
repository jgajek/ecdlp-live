//! Fixed-width, batched FourQ additions for the generic CPU rho walk.
//!
//! The pinned core supplies validated points and verifies final answers. The
//! hot loop keeps GF((2^127-1)^2) arithmetic in two machine words per element,
//! and shares one inversion across the 64-walk batch.

use super::{Point, Walk};
use crypto_bigint::Uint;
use ecdlp_core::fourq;
use num_bigint::BigUint;
use num_traits::ToPrimitive;
use std::sync::OnceLock;

const P: u128 = (1u128 << 127) - 1;
type Fp2 = (u128, u128);

fn parameter_d() -> &'static Fp2 {
    static D: OnceLock<Fp2> = OnceLock::new();
    D.get_or_init(|| {
        assert_eq!(fourq::field_p(), BigUint::from(P));
        from_core(&fourq::param_d())
    })
}

fn from_core(a: &fourq::Fp2) -> Fp2 {
    let x = a.0.to_u128().expect("canonical FourQ coordinate");
    let y = a.1.to_u128().expect("canonical FourQ coordinate");
    assert!(x < P && y < P, "noncanonical FourQ coordinate");
    (x, y)
}

fn to_core(a: Fp2) -> fourq::Fp2 {
    (a.0.into(), a.1.into())
}

#[inline(always)]
fn fp_add(a: u128, b: u128) -> u128 {
    let sum = a + b; // a,b < 2^127, so this cannot overflow u128.
    if sum >= P {
        sum - P
    } else {
        sum
    }
}

#[inline(always)]
fn fp_sub(a: u128, b: u128) -> u128 {
    if a >= b {
        a - b
    } else {
        P - (b - a)
    }
}

#[inline(always)]
fn fp_mul(a: u128, b: u128) -> u128 {
    let lhs = Uint::<2>::from_words([a as u64, (a >> 64) as u64]);
    let rhs = Uint::<2>::from_words([b as u64, (b >> 64) as u64]);
    let (lo, hi) = lhs.mul_wide(&rhs);
    let lo = lo.to_words();
    let hi = hi.to_words();
    let lo = (lo[0] as u128) | ((lo[1] as u128) << 64);
    let hi = (hi[0] as u128) | ((hi[1] as u128) << 64);
    // 2^127 = 1 mod P, hence 2^128 = 2 mod P. Since a,b < P,
    // hi < 2^126, so the first fold fits in u128.
    let folded = (lo & P) + (lo >> 127) + (hi << 1);
    let folded = (folded & P) + (folded >> 127);
    if folded >= P {
        folded - P
    } else {
        folded
    }
}

fn fp_inv(mut a: u128) -> Option<u128> {
    if a == 0 {
        return None;
    }
    let (mut b, mut x, mut y) = (P, 1u128, 0u128);
    while a != 1 && b != 1 {
        if a == 0 || b == 0 {
            return None;
        }
        while a & 1 == 0 {
            a >>= 1;
            x = if x & 1 == 0 { x >> 1 } else { (x + P) >> 1 };
        }
        while b & 1 == 0 {
            b >>= 1;
            y = if y & 1 == 0 { y >> 1 } else { (y + P) >> 1 };
        }
        if a >= b {
            a -= b;
            x = fp_sub(x, y);
        } else {
            b -= a;
            y = fp_sub(y, x);
        }
    }
    Some(if a == 1 { x } else { y })
}

#[inline(always)]
fn f2_add(a: Fp2, b: Fp2) -> Fp2 {
    (fp_add(a.0, b.0), fp_add(a.1, b.1))
}

#[inline(always)]
fn f2_sub(a: Fp2, b: Fp2) -> Fp2 {
    (fp_sub(a.0, b.0), fp_sub(a.1, b.1))
}

#[inline(always)]
fn f2_mul(a: Fp2, b: Fp2) -> Fp2 {
    let aa = fp_mul(a.0, b.0);
    let bb = fp_mul(a.1, b.1);
    let cross = fp_mul(fp_add(a.0, a.1), fp_add(b.0, b.1));
    (fp_sub(aa, bb), fp_sub(fp_sub(cross, aa), bb))
}

fn f2_inv(a: Fp2) -> Option<Fp2> {
    let norm = fp_add(fp_mul(a.0, a.0), fp_mul(a.1, a.1));
    let inverse = fp_inv(norm)?;
    Some((fp_mul(a.0, inverse), fp_sub(0, fp_mul(a.1, inverse))))
}

struct Step {
    numerator_x: Fp2,
    numerator_y: Fp2,
    fallback: bool,
}

pub(super) fn add(walks: &[Walk], table: &[Walk], indices: &[usize]) -> Vec<Point> {
    assert_eq!(walks.len(), indices.len());
    if walks.is_empty() {
        return Vec::new();
    }
    let d = *parameter_d();
    let one = (1, 0);
    let mut steps = Vec::with_capacity(walks.len());
    let mut factors = Vec::with_capacity(walks.len() * 2);
    let mut prefixes = Vec::with_capacity(walks.len() * 2);
    let mut product = one;
    for (walk, &index) in walks.iter().zip(indices) {
        let (Point::FourQ((x1, y1)), Point::FourQ((x2, y2))) = (&walk.q, &table[index].q) else {
            unreachable!("FourQ batch must contain FourQ points")
        };
        let (x1, y1, x2, y2) = (from_core(x1), from_core(y1), from_core(x2), from_core(y2));
        let xx = f2_mul(x1, x2);
        let yy = f2_mul(y1, y2);
        let numerator_x = f2_add(f2_mul(x1, y2), f2_mul(y1, x2));
        let numerator_y = f2_add(yy, xx); // a = -1
        let t = f2_mul(d, f2_mul(xx, yy));
        let denominator_x = f2_add(one, t);
        let denominator_y = f2_sub(one, t);
        let fallback = denominator_x == (0, 0) || denominator_y == (0, 0);
        for denominator in [denominator_x, denominator_y] {
            let factor = if denominator == (0, 0) {
                one
            } else {
                denominator
            };
            product = f2_mul(product, factor);
            prefixes.push(product);
            factors.push(factor);
        }
        steps.push(Step {
            numerator_x,
            numerator_y,
            fallback,
        });
    }

    let mut inverse = f2_inv(product).expect("nonzero FourQ batch product");
    let mut inverted = vec![one; factors.len()];
    for index in (0..factors.len()).rev() {
        let previous = if index == 0 { one } else { prefixes[index - 1] };
        inverted[index] = f2_mul(inverse, previous);
        inverse = f2_mul(inverse, factors[index]);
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
            Point::FourQ((
                to_core(f2_mul(step.numerator_x, inverted[2 * index])),
                to_core(f2_mul(step.numerator_y, inverted[2 * index + 1])),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecdlp_core::rho::SplitMix64;

    #[test]
    fn mersenne_field_matches_big_integer_reference() {
        let mut rng = SplitMix64::new(42);
        let mut values = vec![0, 1, 2, P / 2, P - 2, P - 1];
        values.extend(
            (0..4096).map(|_| (((rng.next_u64() as u128) << 64) | rng.next_u64() as u128) % P),
        );
        let p = BigUint::from(P);
        for a in values {
            let b = (((rng.next_u64() as u128) << 64) | rng.next_u64() as u128) % P;
            assert_eq!(
                fp_add(a, b),
                ((BigUint::from(a) + b) % &p).to_u128().unwrap()
            );
            assert_eq!(
                fp_sub(a, b),
                ((BigUint::from(a) + &p - b) % &p).to_u128().unwrap()
            );
            assert_eq!(
                fp_mul(a, b),
                ((BigUint::from(a) * b) % &p).to_u128().unwrap()
            );
            if a != 0 {
                let inverse = fp_inv(a).unwrap();
                assert_eq!(fp_mul(a, inverse), 1);
                assert_eq!(BigUint::from(inverse), BigUint::from(a).modinv(&p).unwrap());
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
            a: BigUint::from(0u32),
            b: BigUint::from(0u32),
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
