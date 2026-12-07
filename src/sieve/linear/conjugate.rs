//! Finite-field conjugate gradients on B=A^T D A, c=A^T D b.
//! There is no positivity assumption: zero denominators are ordinary breakdowns.
use super::*;

pub(super) fn solve<const L: usize>(
    matrix: &Matrix<L>,
    rhs: &[Uint<L>],
    modulus: &BigUint,
    seed: u64,
    control: &mut Control,
) -> Result<Option<Answer>> {
    control.check()?;
    if rhs.len() != matrix.rows() {
        return Err("conjugate-gradient right-hand side dimension mismatch".into());
    }
    let n = matrix.columns;
    let f = matrix.f;
    let mut x = vec![Uint::ZERO; n];
    if rhs.iter().all(|&v| v == Uint::ZERO) {
        return Ok(Some(Answer {
            vector: vec![BigUint::zero(); n],
            attempts: 0,
        }));
    }
    let mut rng = SplitMix64::new(seed ^ 0x636f_6e6a_7567_6174);
    let diagonal: Vec<_> = (0..matrix.rows())
        .map(|_| random(&f, modulus, &mut rng, true))
        .collect();
    let mut operator = Operator {
        matrix,
        diagonal: Some(diagonal),
        scratch: vec![Uint::ZERO; matrix.rows()],
    };
    // Reuse the row workspace to form D*b. No A^T*D*A matrix is materialized.
    for (i, (&b, &d)) in rhs
        .iter()
        .zip(operator.diagonal.as_ref().unwrap())
        .enumerate()
    {
        if i % 4096 == 0 {
            control.check()?;
        }
        operator.scratch[i] = f.mul(b, d);
    }
    let mut r = vec![Uint::ZERO; n];
    matrix.apply(&operator.scratch, &mut r, true, control)?;
    let mut direction = r.clone();
    let mut product = vec![Uint::ZERO; n];
    let mut norm = dot(&f, &r, &r);
    // A nonzero isotropic residual or a vanished projected RHS is not success.
    // The all-zero original RHS was handled above; all other cases need Ax=b.
    if norm == Uint::ZERO {
        return Ok(None);
    }
    for _ in 0..n {
        control.check()?;
        operator.apply(&direction, &mut product, control)?;
        let denominator = dot(&f, &direction, &product);
        let Some(inverse) = f.inverse(denominator) else {
            return Ok(None);
        };
        let alpha = f.mul(norm, inverse);
        for i in 0..n {
            if i % 4096 == 0 {
                control.check()?;
            }
            x[i] = f.add(x[i], f.mul(alpha, direction[i]));
            r[i] = f.sub(r[i], f.mul(alpha, product[i]));
        }
        if r.iter().all(|&v| v == Uint::ZERO) {
            matrix.apply(&x, &mut operator.scratch, false, control)?;
            return Ok((operator.scratch == rhs).then(|| Answer {
                vector: x.into_iter().map(|v| f.decode(v)).collect(),
                attempts: 1,
            }));
        }
        let next_norm = dot(&f, &r, &r);
        if next_norm == Uint::ZERO {
            return Ok(None);
        }
        // norm was nonzero at entry; inversion cannot silently fail.
        let beta = f.mul(
            next_norm,
            f.inverse(norm)
                .ok_or("lost nonzero conjugate-gradient norm")?,
        );
        for i in 0..n {
            if i % 4096 == 0 {
                control.check()?;
            }
            direction[i] = f.add(r[i], f.mul(beta, direction[i]));
        }
        norm = next_norm;
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
