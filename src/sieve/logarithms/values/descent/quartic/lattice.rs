//! Rank-one modular kernel, reduced by exact dimension-four LLL (delta=3/4).
use super::*;
use crate::fixed::Field;
use crypto_bigint::{Uint, Word};
use num_integer::Integer;
#[cfg(test)]
use num_rational::BigRational;

#[cfg(test)]
type Rat = BigRational;
type Matrix = [Vector; 4];
#[cfg(test)]
type Gram = ([[Rat; 4]; 4], [Rat; 4]);
type IntegerGram = [[BigInt; 4]; 4];
type FractionFreeGram = ([[BigInt; 4]; 4], [BigInt; 4]);

// These powers depend on the field generator, not on a target shift. A
// parallel target search evaluates hundreds of thousands of shifts against
// the same alpha, so construct both sides of the Frobenius constraint once.
pub(super) struct Powers {
    direct: [Fp2; 4],
    conjugate: [Fp2; 4],
    fixed: Option<FixedPowers>,
}

struct FixedPowers {
    field: Field<2>,
    direct: [(Uint<2>, Uint<2>); 4],
}

impl Powers {
    pub(super) fn new(alpha: &Fp2, p: &BigUint) -> Self {
        let square = alpha.multiply(alpha, p);
        let cube = square.multiply(alpha, p);
        let direct = [Fp2::one(), alpha.clone(), square, cube];
        let conjugate = std::array::from_fn(|i| conjugate(&direct[i], p));
        let fixed = (Word::BITS == 64
            && p.bits() == 128
            && p > &BigUint::from(2u32)
            && p.bit(0)
            && direct.iter().all(|v| v.re < *p && v.im < *p))
        .then(|| {
            let field = Field::<2>::new(p);
            let direct =
                std::array::from_fn(|i| (field.encode(&direct[i].re), field.encode(&direct[i].im)));
            FixedPowers { field, direct }
        });
        Self {
            direct,
            conjugate,
            fixed,
        }
    }
}

// A fixed-width Montgomery projection avoids full Fp2 products in the
// SS-128 Frobenius constraint. Keep the arbitrary-precision path for wider
// fields and noncanonical inputs; seven matched signed pairs favored this
// path, with an opt-out for unusual field-log geometries.
fn basis_with_fixed_projection(
    powers: &Powers,
    target: &Fp2,
    p: &BigUint,
    control: &linear::Control,
    fast_inverse: bool,
) -> Result<Matrix> {
    let Some(fixed) = &powers.fixed else {
        return basis_with_inverse(powers, target, p, control, fast_inverse);
    };
    if target.re >= *p || target.im >= *p {
        return basis_with_inverse(powers, target, p, control, fast_inverse);
    }
    control.check()?;
    let field = &fixed.field;
    let re = field.encode(&target.re);
    let im = field.encode(&target.im);
    if field.add(field.square(re), field.square(im)) != field.one {
        return Err("Frobenius lift requires a bounded norm-one field target".into());
    }
    let one_minus_re = field.sub(field.one, re);
    let mut coefficients: Vec<BigUint> = fixed
        .direct
        .iter()
        .map(|&(a, b)| field.decode(field.sub(field.mul(one_minus_re, a), field.mul(im, b))))
        .collect();
    if coefficients.iter().all(BigUint::is_zero) {
        let one_plus_re = field.add(field.one, re);
        coefficients = fixed
            .direct
            .iter()
            .map(|&(a, b)| field.decode(field.sub(field.mul(one_plus_re, b), field.mul(im, a))))
            .collect();
    }
    basis_from_coefficients(&coefficients, p, control, fast_inverse)
}

#[cfg(test)]
fn nearest(value: &Rat) -> BigInt {
    let numerator = value.numer();
    let denominator = value.denom();
    let mut q = numerator / denominator;
    if BigInt::from(2u32) * (numerator.abs() % denominator) > *denominator {
        q += if numerator.is_negative() { -1 } else { 1 };
    }
    q
}
fn nearest_fraction(numerator: &BigInt, denominator: &BigInt) -> BigInt {
    // Gram determinants are positive. Most size-reduction coefficients are
    // already within (-1/2, 1/2), so avoid a large-integer division there.
    if numerator.magnitude() < denominator.magnitude() {
        if (numerator.magnitude() << 1) <= *denominator.magnitude() {
            return BigInt::zero();
        }
        return if numerator.is_negative() {
            -BigInt::one()
        } else {
            BigInt::one()
        };
    }
    // A size-reduction quotient usually fits in a few bits. Divide the top
    // 64 denominator bits into the matching numerator prefix, then certify
    // the estimate against the *full* integers. The certificate makes this
    // only a speed path: an out-of-range estimate falls back to div_rem.
    let absolute = numerator.magnitude();
    let divisor = denominator.magnitude();
    if divisor.bits() >= 64 && absolute.bits() - divisor.bits() <= 20 {
        let shift = divisor.bits() - 64;
        if let (Some(top_divisor), Some(top_numerator)) =
            ((divisor >> shift).to_u64(), (absolute >> shift).to_u128())
        {
            let estimate = top_numerator / u128::from(top_divisor);
            if let Ok(mut q) = u64::try_from(estimate) {
                let mut product = divisor * q;
                if product > *absolute && q > 0 {
                    q -= 1;
                    product -= divisor;
                }
                if product <= *absolute {
                    let remainder = absolute - product;
                    if remainder < *divisor {
                        if (remainder << 1) > *divisor {
                            q += 1;
                        }
                        let answer = BigInt::from(q);
                        return if numerator.is_negative() {
                            -answer
                        } else {
                            answer
                        };
                    }
                }
            }
        }
    }
    // Exact quotient and remainder avoid a second large multiplication here.
    let (mut q, remainder) = numerator.div_rem(denominator);
    if BigInt::from(2u32) * remainder.abs() > *denominator {
        q += if numerator.is_negative() { -1 } else { 1 };
    }
    q
}

fn inverse_u128(a: u128, p: u128) -> Option<u128> {
    if p <= 2 || p & 1 == 0 || a == 0 || a >= p {
        return None;
    }
    let half = |x: u128| {
        if x & 1 == 0 {
            x >> 1
        } else {
            // Both x and p are odd. Sum the halves to avoid overflowing
            // u128 when their 129-bit sum is divided by two.
            (x >> 1) + (p >> 1) + 1
        }
    };
    let sub = |x: u128, y: u128| {
        if x >= y {
            x - y
        } else {
            p - (y - x)
        }
    };
    let (mut u, mut v) = (a, p);
    let (mut x, mut y) = (1u128, 0u128);
    while u != 1 && v != 1 {
        if u == 0 || v == 0 {
            return None;
        }
        while u & 1 == 0 {
            u >>= 1;
            x = half(x);
        }
        while v & 1 == 0 {
            v >>= 1;
            y = half(y);
        }
        if u >= v {
            u -= v;
            x = sub(x, y);
        } else {
            v -= u;
            y = sub(y, x);
        }
    }
    Some(if u == 1 { x } else { y })
}
#[cfg(test)]
fn integer_gram(basis: &Matrix) -> IntegerGram {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            basis[i]
                .iter()
                .zip(&basis[j])
                .fold(BigInt::zero(), |sum, (a, b)| sum + a * b)
        })
    })
}
// The initial modular-kernel basis has p on the pivot axis in row zero.
// Each other row has one on its own non-pivot axis and a signed pivot value.
// Build its Gram matrix from ten products rather than sixteen full dot sums.
fn sparse_initial_gram(basis: &Matrix, pivot: usize) -> IntegerGram {
    let mut dots: IntegerGram = std::array::from_fn(|_| std::array::from_fn(|_| BigInt::zero()));
    for i in 0..4 {
        for j in i..4 {
            let mut value = &basis[i][pivot] * &basis[j][pivot];
            if i == j && i > 0 {
                value += 1u32;
            }
            if i == j {
                dots[i][i] = value;
            } else {
                dots[i][j] = value.clone();
                dots[j][i] = value;
            }
        }
    }
    dots
}
#[cfg(test)]
fn gram_from_dots(dots: &IntegerGram) -> Result<Gram> {
    let mut mu: [[Rat; 4]; 4] = std::array::from_fn(|_| std::array::from_fn(|_| Rat::zero()));
    let mut norms: [Rat; 4] = std::array::from_fn(|_| Rat::zero());
    for i in 0..4 {
        let mut squared = Rat::from_integer(dots[i][i].clone());
        for j in 0..i {
            let mut projected = Rat::from_integer(dots[i][j].clone());
            for k in 0..j {
                projected -= &mu[i][k] * &mu[j][k] * &norms[k];
            }
            mu[i][j] = projected / &norms[j];
            squared -= &mu[i][j] * &mu[i][j] * &norms[j];
        }
        norms[i] = squared;
        if norms[i] <= Rat::zero() {
            return Err("singular exact quartic lattice".into());
        }
    }
    Ok((mu, norms))
}
// Fraction-free Gram-Schmidt. D[j] is the determinant of the leading
// (j+1)-square Gram matrix and lambda[i][j] = D[j] * mu[i][j]. Thus all
// rounding and Lovasz comparisons can use integers without reducing a
// BigRational at every LLL step.
fn fraction_free_gram(dots: &IntegerGram) -> Result<FractionFreeGram> {
    let mut lambda: [[BigInt; 4]; 4] =
        std::array::from_fn(|_| std::array::from_fn(|_| BigInt::zero()));
    let mut determinants: [BigInt; 4] = std::array::from_fn(|_| BigInt::zero());
    fraction_free_gram_suffix(dots, &mut lambda, &mut determinants, 0, 4)?;
    Ok((lambda, determinants))
}

fn fraction_free_gram_suffix(
    dots: &IntegerGram,
    lambda: &mut [[BigInt; 4]; 4],
    determinants: &mut [BigInt; 4],
    start: usize,
    end: usize,
) -> Result<()> {
    for j in start..end {
        for i in j..4 {
            let mut value = dots[i][j].clone();
            for h in 0..j {
                let numerator = &determinants[h] * value - &lambda[i][h] * &lambda[j][h];
                value = if h == 0 {
                    numerator
                } else {
                    let (quotient, remainder) = numerator.div_rem(&determinants[h - 1]);
                    if !remainder.is_zero() {
                        return Err("nonintegral fraction-free quartic Gram update".into());
                    }
                    quotient
                };
            }
            if i == j {
                if value <= BigInt::zero() {
                    return Err("singular exact quartic lattice".into());
                }
                determinants[j] = value.clone();
            }
            lambda[i][j] = value;
        }
    }
    Ok(())
}

// Swap adjacent basis rows i and k=i+1 without replaying Gram-Schmidt.
// The prefix before i and the full span through k are unchanged, so only
// D[i] and the two affected columns of lambda can change. These are the
// exact integer LLL interchange identities; every division is certified.
fn swap_fraction_free_gram(
    lambda: &mut [[BigInt; 4]; 4],
    determinants: &mut [BigInt; 4],
    k: usize,
) -> Result<()> {
    let i = k - 1;
    let prior = if i == 0 {
        BigInt::one()
    } else {
        determinants[i - 1].clone()
    };
    let old_di = determinants[i].clone();
    let old_dk = determinants[k].clone();
    let cross = lambda[k][i].clone();
    let numerator = &prior * &old_dk + &cross * &cross;
    let (new_di, remainder) = numerator.div_rem(&old_di);
    if !remainder.is_zero() || new_di <= BigInt::zero() {
        return Err("nonintegral quartic Gram interchange".into());
    }
    for row in lambda.iter_mut().skip(k + 1) {
        let old_li = row[i].clone();
        let old_lk = row[k].clone();
        let ni = &cross * &old_li + &prior * &old_lk;
        let nk = &old_dk * &old_li - &cross * &old_lk;
        let (new_li, ri) = ni.div_rem(&old_di);
        let (new_lk, rk) = nk.div_rem(&old_di);
        if !ri.is_zero() || !rk.is_zero() {
            return Err("nonintegral quartic Gram interchange".into());
        }
        row[i] = new_li;
        row[k] = new_lk;
    }
    for j in 0..i {
        let (earlier, later) = lambda.split_at_mut(k);
        std::mem::swap(&mut earlier[i][j], &mut later[0][j]);
    }
    determinants[i] = new_di.clone();
    lambda[i][i] = new_di;
    Ok(())
}
#[cfg(test)]
fn gram(basis: &Matrix) -> Result<Gram> {
    gram_from_dots(&integer_gram(basis))
}
fn reduce(mut basis: Matrix, mut dots: IntegerGram, control: &linear::Control) -> Result<Matrix> {
    // Row operations on the basis induce exact updates to its integer Gram
    // matrix. Rebuilding all 16 dot products on every LLL pass is avoidable.
    #[cfg(test)]
    assert_eq!(dots, integer_gram(&basis));
    let (mut lambda, mut determinants) = fraction_free_gram(&dots)?;
    let mut k = 1;
    let mut iterations = 0;
    while k < 4 {
        control.check()?;
        iterations += 1;
        if iterations > 4096 {
            return Err("quartic lattice reduction exceeded its work bound".into());
        }
        // At most three bounded row updates follow this iteration's stop check.
        // Checking again for every row adds clock reads to the descent hot path.
        for j in (0..k).rev() {
            let q = nearest_fraction(&lambda[k][j], &determinants[j]);
            if !q.is_zero() {
                let old_kj = dots[k][j].clone();
                let next_kk = &dots[k][k] - (&q * &old_kj * 2u32) + (&q * &q * &dots[j][j]);
                #[allow(
                    clippy::needless_range_loop,
                    reason = "symmetric Gram updates index two rows"
                )]
                for i in 0..4 {
                    if i != k {
                        let next = &dots[k][i] - &q * &dots[j][i];
                        dots[k][i] = next.clone();
                        dots[i][k] = next;
                    }
                }
                dots[k][k] = next_kk;
                let (earlier, current) = basis.split_at_mut(k);
                for (value, other) in current[0].iter_mut().zip(&earlier[j]) {
                    *value -= &q * other;
                }
                if basis[k].iter().any(|x| x.bits() > 1024) {
                    return Err("quartic lattice coefficient exceeds its resource bound".into());
                }
                // Subtracting q*b_j leaves every leading Gram determinant
                // fixed. Update only the integer Gram-Schmidt numerators.
                let (earlier, current) = lambda.split_at_mut(k);
                for (component, source) in current[0].iter_mut().zip(&earlier[j]).take(j) {
                    *component -= &q * source;
                }
                current[0][j] -= &q * &determinants[j];
            }
        }
        #[cfg(test)]
        assert_eq!(dots, integer_gram(&basis));
        #[cfg(test)]
        assert_eq!(
            (lambda.clone(), determinants.clone()),
            fraction_free_gram(&dots)?
        );
        let previous = &lambda[k][k - 1];
        let prior_prior = if k == 1 {
            BigInt::one()
        } else {
            determinants[k - 2].clone()
        };
        if BigInt::from(4u32) * &determinants[k] * prior_prior
            >= BigInt::from(3u32) * &determinants[k - 1] * &determinants[k - 1]
                - BigInt::from(4u32) * previous * previous
        {
            k += 1;
        } else {
            basis.swap(k, k - 1);
            dots.swap(k, k - 1);
            for row in &mut dots {
                row.swap(k, k - 1);
            }
            #[cfg(test)]
            assert_eq!(dots, integer_gram(&basis));
            swap_fraction_free_gram(&mut lambda, &mut determinants, k)?;
            #[cfg(test)]
            assert_eq!(
                (lambda.clone(), determinants.clone()),
                fraction_free_gram(&dots)?
            );
            k = k.saturating_sub(1).max(1);
        }
    }
    control.check()?;
    Ok(basis)
}

pub(super) fn basis(
    alpha: &Fp2,
    target: &Fp2,
    p: &BigUint,
    control: &linear::Control,
) -> Result<Matrix> {
    // Preserve the old error path before constructing powers modulo p.
    if p.bits() > 512 || p <= &BigUint::from(2u32) {
        return Err("Frobenius lift requires a bounded norm-one field target".into());
    }
    let powers = Powers::new(alpha, p);
    basis_precomputed(&powers, target, p, control)
}

pub(super) fn basis_precomputed(
    powers: &Powers,
    target: &Fp2,
    p: &BigUint,
    control: &linear::Control,
) -> Result<Matrix> {
    static FAST_INVERSE: OnceLock<bool> = OnceLock::new();
    // The signed SS-128 comparisons favor the fixed-width inverse. Keep an
    // explicit opt-out for diagnostics and the arbitrary-precision fallback.
    let fast = *FAST_INVERSE
        .get_or_init(|| std::env::var("ECDLP_QUARTIC_U128_INVERSE").as_deref() != Ok("0"));
    static FIXED_PROJECTION: OnceLock<bool> = OnceLock::new();
    if *FIXED_PROJECTION
        .get_or_init(|| std::env::var("ECDLP_QUARTIC_FIXED_PROJECTION").as_deref() != Ok("0"))
        && powers.fixed.is_some()
    {
        return basis_with_fixed_projection(powers, target, p, control, fast);
    }
    basis_with_inverse(powers, target, p, control, fast)
}

fn basis_with_inverse(
    powers: &Powers,
    target: &Fp2,
    p: &BigUint,
    control: &linear::Control,
    fast: bool,
) -> Result<Matrix> {
    control.check()?;
    if p.bits() > 512
        || p <= &BigUint::from(2u32)
        || (&target.re * &target.re + &target.im * &target.im) % p != BigUint::one()
    {
        return Err("Frobenius lift requires a bounded norm-one field target".into());
    }
    let mut columns = Vec::with_capacity(4);
    for i in 0..4 {
        let power = &powers.direct[i];
        let right = target.multiply(&powers.conjugate[i], p);
        columns.push(Fp2 {
            re: (&power.re + p - right.re) % p,
            im: (&power.im + p - right.im) % p,
        });
    }
    let real = columns.iter().any(|v| !v.re.is_zero());
    let coefficients: Vec<BigUint> = columns
        .iter()
        .map(|v| if real { v.re.clone() } else { v.im.clone() })
        .collect();
    basis_from_coefficients(&coefficients, p, control, fast)
}

fn basis_from_coefficients(
    coefficients: &[BigUint],
    p: &BigUint,
    control: &linear::Control,
    fast: bool,
) -> Result<Matrix> {
    let pivot = coefficients
        .iter()
        .position(|v| !v.is_zero())
        .ok_or("zero Frobenius constraint")?;
    let inverse = if fast && p.bits() <= 128 {
        let modulus = p.to_u128().ok_or("quartic modulus does not fit u128")?;
        let coefficient = coefficients[pivot]
            .to_u128()
            .ok_or("quartic coefficient does not fit u128")?;
        BigUint::from(
            inverse_u128(coefficient, modulus).ok_or("noninvertible Frobenius constraint")?,
        )
    } else {
        coefficients[pivot]
            .modinv(p)
            .ok_or("noninvertible Frobenius constraint")?
    };
    let mut basis: Matrix = std::array::from_fn(|_| std::array::from_fn(|_| BigInt::zero()));
    basis[0][pivot] = BigInt::from(p.clone());
    let mut row = 1;
    for axis in 0..4 {
        if axis == pivot {
            continue;
        }
        basis[row][axis] = BigInt::one();
        let value = &coefficients[axis] * &inverse % p;
        basis[row][pivot] = if &value * 2u32 > *p {
            BigInt::from(p - value)
        } else {
            -BigInt::from(value)
        };
        row += 1;
    }
    let dots = sparse_initial_gram(&basis, pivot);
    reduce(basis, dots, control)
}

#[cfg(test)]
mod tests;
