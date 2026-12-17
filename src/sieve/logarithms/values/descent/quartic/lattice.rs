//! Rank-one modular kernel, reduced by exact dimension-four LLL (delta=3/4).
use super::*;
use num_rational::BigRational;

type Rat = BigRational;
type Matrix = [Vector; 4];
type Gram = ([[Rat; 4]; 4], [Rat; 4]);
type IntegerGram = [[BigInt; 4]; 4];

fn nearest(value: &Rat) -> BigInt {
    let numerator = value.numer();
    let denominator = value.denom();
    let mut q = numerator / denominator;
    if BigInt::from(2u32) * (numerator.abs() % denominator) > *denominator {
        q += if numerator.is_negative() { -1 } else { 1 };
    }
    q
}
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
#[cfg(test)]
fn gram(basis: &Matrix) -> Result<Gram> {
    gram_from_dots(&integer_gram(basis))
}
fn reduce(mut basis: Matrix, control: &linear::Control) -> Result<Matrix> {
    let delta = Rat::new(3.into(), 4.into());
    // Row operations on the basis induce exact updates to its integer Gram
    // matrix. Rebuilding all 16 dot products on every LLL pass is avoidable.
    let mut dots = integer_gram(&basis);
    let mut k = 1;
    let mut iterations = 0;
    while k < 4 {
        control.check()?;
        iterations += 1;
        if iterations > 4096 {
            return Err("quartic lattice reduction exceeded its work bound".into());
        }
        let (mut mu, norms) = gram_from_dots(&dots)?;
        for j in (0..k).rev() {
            control.check()?;
            let q = nearest(&mu[k][j]);
            if !q.is_zero() {
                let old_kj = dots[k][j].clone();
                let next_kk = &dots[k][k] - (&q * &old_kj * 2u32) + (&q * &q * &dots[j][j]);
                #[expect(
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
                let row = basis[j].clone();
                for (value, other) in basis[k].iter_mut().zip(row) {
                    *value -= &q * other;
                }
                if basis[k].iter().any(|x| x.bits() > 1024) {
                    return Err("quartic lattice coefficient exceeds its resource bound".into());
                }
                // Subtracting q*b_j leaves the orthogonal component of b_k
                // unchanged. Update only its Gram-Schmidt coefficients;
                // b_0..b_{k-1} and every squared orthogonal norm stay fixed.
                let q_rat = Rat::from_integer(q);
                let (earlier, current) = mu.split_at_mut(k);
                for (component, source) in current[0].iter_mut().zip(&earlier[j]).take(j) {
                    *component -= &q_rat * source;
                }
                current[0][j] -= q_rat;
            }
        }
        #[cfg(test)]
        assert_eq!(dots, integer_gram(&basis));
        let previous = &mu[k][k - 1];
        if norms[k] >= (&delta - previous * previous) * &norms[k - 1] {
            k += 1;
        } else {
            basis.swap(k, k - 1);
            dots.swap(k, k - 1);
            for row in &mut dots {
                row.swap(k, k - 1);
            }
            #[cfg(test)]
            assert_eq!(dots, integer_gram(&basis));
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
    control.check()?;
    if p.bits() > 512
        || p <= &BigUint::from(2u32)
        || (&target.re * &target.re + &target.im * &target.im) % p != BigUint::one()
    {
        return Err("Frobenius lift requires a bounded norm-one field target".into());
    }
    let mut columns = Vec::with_capacity(4);
    let mut power = Fp2::one();
    for _ in 0..4 {
        let right = target.multiply(&conjugate(&power, p), p);
        columns.push(Fp2 {
            re: (&power.re + p - right.re) % p,
            im: (&power.im + p - right.im) % p,
        });
        power = power.multiply(alpha, p);
    }
    let real = columns.iter().any(|v| !v.re.is_zero());
    let coefficients: Vec<BigUint> = columns
        .iter()
        .map(|v| if real { v.re.clone() } else { v.im.clone() })
        .collect();
    let pivot = coefficients
        .iter()
        .position(|v| !v.is_zero())
        .ok_or("zero Frobenius constraint")?;
    let inverse = coefficients[pivot]
        .modinv(p)
        .ok_or("noninvertible Frobenius constraint")?;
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
    reduce(basis, control)
}

#[cfg(test)]
mod tests;
