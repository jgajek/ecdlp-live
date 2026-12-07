//! Finite-field conjugate gradients in the smaller column or row space.
//! There is no positivity assumption: zero denominators are ordinary breakdowns.
use super::*;

struct Normal<'a, const L: usize> {
    matrix: &'a Matrix<L>,
    dual: bool,
    diagonal: Vec<Uint<L>>,
    scratch: Vec<Uint<L>>,
}
impl<const L: usize> Normal<'_, L> {
    fn apply(
        &mut self,
        input: &[Uint<L>],
        output: &mut [Uint<L>],
        control: &mut Control,
    ) -> Result<()> {
        // Wide A: A*D*A^T in row space. Tall/square A: A^T*D*A.
        self.matrix
            .apply(input, &mut self.scratch, self.dual, control)?;
        for (i, (value, &d)) in self.scratch.iter_mut().zip(&self.diagonal).enumerate() {
            if i % 4096 == 0 {
                control.check()?;
            }
            *value = self.matrix.f.mul(*value, d);
        }
        self.matrix
            .apply(&self.scratch, output, !self.dual, control)
    }
}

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
    let dual = matrix.rows() < matrix.columns;
    let n = if dual { matrix.rows() } else { matrix.columns };
    let f = matrix.f;
    let mut x = vec![Uint::ZERO; n];
    if rhs.iter().all(|&v| v == Uint::ZERO) {
        return Ok(Some(Answer {
            vector: vec![BigUint::zero(); matrix.columns],
            attempts: 0,
        }));
    }
    let mut rng = SplitMix64::new(seed ^ 0x636f_6e6a_7567_6174);
    let workspace = if dual { matrix.columns } else { matrix.rows() };
    let diagonal: Vec<_> = (0..workspace)
        .map(|_| random(&f, modulus, &mut rng, true))
        .collect();
    let mut operator = Normal {
        matrix,
        dual,
        diagonal,
        scratch: vec![Uint::ZERO; workspace],
    };
    // Reuse the row workspace to form D*b. No A^T*D*A matrix is materialized.
    let mut r = vec![Uint::ZERO; n];
    if dual {
        r.copy_from_slice(rhs);
    } else {
        for (i, (&b, &d)) in rhs.iter().zip(&operator.diagonal).enumerate() {
            if i % 4096 == 0 {
                control.check()?;
            }
            operator.scratch[i] = f.mul(b, d);
        }
        matrix.apply(&operator.scratch, &mut r, true, control)?;
    }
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
            let solution = if dual {
                // y solves A*D*A^T*y=b; x=D*A^T*y solves the original system.
                matrix.apply(&x, &mut operator.scratch, true, control)?;
                for (i, (v, &d)) in operator
                    .scratch
                    .iter_mut()
                    .zip(&operator.diagonal)
                    .enumerate()
                {
                    if i % 4096 == 0 {
                        control.check()?;
                    }
                    *v = f.mul(*v, d);
                }
                operator.scratch
            } else {
                x
            };
            let mut residual = vec![Uint::ZERO; matrix.rows()];
            matrix.apply(&solution, &mut residual, false, control)?;
            return Ok((residual == rhs).then(|| Answer {
                vector: solution.into_iter().map(|v| f.decode(v)).collect(),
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
