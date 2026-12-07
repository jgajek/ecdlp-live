//! Scalar Wiedemann with Berlekamp–Massey and O(rows+columns+nonzeros) storage.
//! Every randomized answer is checked; an exhausted search proves nothing about rank.
mod filter;
use super::{Mode, System};
use crate::{fixed::Field, Result};
use crypto_bigint::{Limb, Uint};
use ecdlp_core::rho::SplitMix64;
use num_bigint::BigUint;
use num_traits::Zero;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

pub(super) struct Control {
    deadline: Instant,
    stop: Arc<AtomicBool>,
    pub applications: u64,
}
impl Control {
    pub fn new(deadline: Instant, stop: Arc<AtomicBool>) -> Self {
        Self {
            deadline,
            stop,
            applications: 0,
        }
    }
    fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) || Instant::now() >= self.deadline {
            return Err(
                "native linear algebra stopped before a verified result; no certificate written"
                    .into(),
            );
        }
        Ok(())
    }
}
pub(super) struct Answer {
    pub vector: Vec<BigUint>,
    pub attempts: u32,
}

struct Matrix<const L: usize> {
    f: Field<L>,
    columns: usize,
    offsets: Vec<usize>,
    indices: Vec<usize>,
    values: Vec<Uint<L>>,
}
impl<const L: usize> Matrix<L> {
    fn new(system: &System, modulus: &BigUint, control: &Control) -> Result<Self> {
        control.check()?;
        let f = Field::new(modulus);
        let mut matrix = Self {
            f,
            columns: system.columns,
            offsets: vec![0],
            indices: vec![],
            values: vec![],
        };
        for entries in &system.rows {
            control.check()?;
            let mut row = entries.clone();
            row.sort_unstable_by_key(|&(column, _)| column);
            let mut i = 0;
            while i < row.len() {
                let column = row[i].0;
                let mut value = Uint::ZERO;
                while i < row.len() && row[i].0 == column {
                    if i % 4096 == 0 {
                        control.check()?;
                    }
                    let coefficient = row[i].1;
                    let scalar = f.encode(&(BigUint::from(coefficient.unsigned_abs()) % modulus));
                    value = if coefficient < 0 {
                        f.sub(value, scalar)
                    } else {
                        f.add(value, scalar)
                    };
                    i += 1;
                }
                if value != Uint::ZERO {
                    matrix.indices.push(column);
                    matrix.values.push(value);
                }
            }
            matrix.offsets.push(matrix.indices.len());
        }
        Ok(matrix)
    }
    fn rows(&self) -> usize {
        self.offsets.len() - 1
    }
    fn apply(
        &self,
        input: &[Uint<L>],
        out: &mut [Uint<L>],
        transpose: bool,
        control: &mut Control,
    ) -> Result<()> {
        control.check()?;
        out.fill(Uint::ZERO);
        let negative_one = self.f.neg(self.f.one);
        for row in 0..self.rows() {
            if row % 256 == 0 {
                control.check()?;
            }
            for entry in self.offsets[row]..self.offsets[row + 1] {
                if entry % 4096 == 0 {
                    control.check()?;
                }
                let col = self.indices[entry];
                let input = if transpose { input[row] } else { input[col] };
                // Most relation exponents are +/-1: avoid a Montgomery multiply.
                let product = if self.values[entry] == self.f.one {
                    input
                } else if self.values[entry] == negative_one {
                    self.f.neg(input)
                } else {
                    self.f.mul(self.values[entry], input)
                };
                if transpose {
                    out[col] = self.f.add(out[col], product);
                } else {
                    out[row] = self.f.add(out[row], product);
                }
            }
        }
        control.applications = control
            .applications
            .checked_add(1)
            .ok_or("matrix application counter overflow")?;
        Ok(())
    }
}

// Rectangular kernel search uses B=A^T D A with a fresh nonzero random row
// diagonal. A candidate from ker(B) is accepted ONLY after checking A*x=0.
struct Operator<'a, const L: usize> {
    matrix: &'a Matrix<L>,
    diagonal: Option<Vec<Uint<L>>>,
    scratch: Vec<Uint<L>>,
}
impl<const L: usize> Operator<'_, L> {
    fn apply(
        &mut self,
        input: &[Uint<L>],
        out: &mut [Uint<L>],
        control: &mut Control,
    ) -> Result<()> {
        self.matrix.apply(
            input,
            if self.diagonal.is_some() {
                &mut self.scratch
            } else {
                out
            },
            false,
            control,
        )?;
        if let Some(diagonal) = &self.diagonal {
            for (x, d) in self.scratch.iter_mut().zip(diagonal) {
                *x = self.matrix.f.mul(*x, *d);
            }
            self.matrix.apply(&self.scratch, out, true, control)?;
        }
        Ok(())
    }
}

fn random<const L: usize>(
    f: &Field<L>,
    modulus: &BigUint,
    rng: &mut SplitMix64,
    nonzero: bool,
) -> Uint<L> {
    loop {
        let bytes: Vec<_> = (0..(L * Limb::BYTES).div_ceil(8))
            .flat_map(|_| rng.next_u64().to_le_bytes())
            .collect();
        let value = BigUint::from_bytes_le(&bytes) % modulus;
        if !nonzero || !value.is_zero() {
            return f.encode(&value);
        }
    }
}
fn dot<const L: usize>(f: &Field<L>, a: &[Uint<L>], b: &[Uint<L>]) -> Uint<L> {
    a.iter()
        .zip(b)
        .fold(Uint::ZERO, |sum, (&x, &y)| f.add(sum, f.mul(x, y)))
}

// C[0]=1 and sum_i C[i] s[t-i]=0. Reverse C to obtain f(A)v=0.
fn minimal<const L: usize>(
    f: &Field<L>,
    sequence: &[Uint<L>],
    control: &Control,
) -> Result<Vec<Uint<L>>> {
    let mut c = vec![f.one];
    let mut b = vec![f.one];
    let (mut degree, mut shift, mut previous_inverse) = (0, 1, f.one);
    for t in 0..sequence.len() {
        control.check()?;
        let mut discrepancy = sequence[t];
        for i in 1..=degree {
            discrepancy = f.add(discrepancy, f.mul(c[i], sequence[t - i]));
        }
        if discrepancy == Uint::ZERO {
            shift += 1;
            continue;
        }
        let scale = f.mul(discrepancy, previous_inverse);
        let old = if 2 * degree <= t {
            Some(c.clone())
        } else {
            None
        };
        c.resize(c.len().max(b.len() + shift), Uint::ZERO);
        for i in 0..b.len() {
            c[i + shift] = f.sub(c[i + shift], f.mul(scale, b[i]));
        }
        if let Some(old) = old {
            degree = t + 1 - degree;
            b = old;
            previous_inverse = f
                .inverse(discrepancy)
                .ok_or("noninvertible recurrence discrepancy")?;
            shift = 1;
        } else {
            shift += 1;
        }
    }
    c.resize(degree + 1, Uint::ZERO);
    c.reverse();
    Ok(c)
}

fn tail<const L: usize>(
    operator: &mut Operator<L>,
    polynomial: &[Uint<L>],
    v: &[Uint<L>],
    control: &mut Control,
) -> Result<Vec<Uint<L>>> {
    let f = operator.matrix.f;
    let mut out = vec![Uint::ZERO; v.len()];
    let mut next = out.clone();
    if polynomial.len() <= 1 {
        return Ok(out);
    }
    let leading = *polynomial.last().unwrap();
    if leading == f.one {
        out.copy_from_slice(v);
    } else {
        for (x, &value) in out.iter_mut().zip(v) {
            *x = f.mul(leading, value);
        }
    }
    for &coefficient in polynomial[1..polynomial.len() - 1].iter().rev() {
        operator.apply(&out, &mut next, control)?;
        if coefficient != Uint::ZERO {
            for i in 0..v.len() {
                next[i] = f.add(
                    next[i],
                    if coefficient == f.one {
                        v[i]
                    } else {
                        f.mul(coefficient, v[i])
                    },
                );
            }
        }
        std::mem::swap(&mut out, &mut next);
    }
    Ok(out)
}

pub(super) fn run<const L: usize>(
    system: &System,
    modulus: &BigUint,
    mode: Mode,
    attempts: u32,
    seed: u64,
    control: &mut Control,
) -> Result<Answer> {
    execute::<L>(system, modulus, mode, attempts, seed, control, false)
}
pub(super) fn run_filtered<const L: usize>(
    system: &System,
    modulus: &BigUint,
    mode: Mode,
    attempts: u32,
    seed: u64,
    control: &mut Control,
) -> Result<Answer> {
    execute::<L>(system, modulus, mode, attempts, seed, control, true)
}
fn execute<const L: usize>(
    system: &System,
    modulus: &BigUint,
    mode: Mode,
    attempts: u32,
    seed: u64,
    control: &mut Control,
    filtered: bool,
) -> Result<Answer> {
    control.check()?;
    let matrix = Matrix::<L>::new(system, modulus, control)?;
    let f = matrix.f;
    let rhs = system
        .rhs
        .as_ref()
        .map(|values| {
            values
                .iter()
                .map(|s| super::number(s, modulus).map(|x| f.encode(&x)))
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;

    if !filtered {
        return search(&matrix, rhs, modulus, mode, attempts, seed, control);
    }
    let mut reduced = filter::reduce(&matrix, rhs.as_deref(), control)?;
    // A consistent singular square input may leave a rectangular core. The
    // existing inhomogeneous search accepts square operators, so retain its
    // original behavior rather than discard constraints or assume full rank.
    if mode == Mode::Solve && reduced.matrix.rows() != reduced.matrix.columns {
        reduced.stats.used = false;
        eprintln!("Sparse filter: {}", serde_json::to_string(&reduced.stats)?);
        drop(reduced);
        return search(&matrix, rhs, modulus, mode, attempts, seed, control);
    }
    eprintln!("Sparse filter: {}", serde_json::to_string(&reduced.stats)?);
    let free = if mode == Mode::Kernel {
        reduced.free_column()
    } else {
        None
    };
    let (core, passes) = if reduced.matrix.columns == 0 || free.is_some() {
        if mode == Mode::Kernel && free.is_none() {
            return Err(
                "sparse elimination found a trivial kernel; no nonzero certificate exists".into(),
            );
        }
        (vec![Uint::ZERO; reduced.matrix.columns], 0)
    } else {
        let answer = search(
            &reduced.matrix,
            reduced.rhs.clone(),
            modulus,
            mode,
            attempts,
            seed,
            control,
        )?;
        (
            answer.vector.iter().map(|x| f.encode(x)).collect(),
            answer.attempts,
        )
    };
    let vector = reduced.lift(&core, free, control)?;
    let mut residual = vec![Uint::ZERO; matrix.rows()];
    matrix.apply(&vector, &mut residual, false, control)?;
    let valid = match mode {
        Mode::Solve => Some(&residual) == rhs.as_ref(),
        Mode::Kernel => {
            vector.iter().any(|x| *x != Uint::ZERO) && residual.iter().all(|x| *x == Uint::ZERO)
        }
    };
    if !valid {
        return Err("filtered reconstruction failed the original native residual".into());
    }
    Ok(Answer {
        vector: vector.iter().map(|x| f.decode(*x)).collect(),
        attempts: passes,
    })
}
fn search<const L: usize>(
    matrix: &Matrix<L>,
    rhs: Option<Vec<Uint<L>>>,
    modulus: &BigUint,
    mode: Mode,
    attempts: u32,
    seed: u64,
    control: &mut Control,
) -> Result<Answer> {
    control.check()?;
    let f = matrix.f;
    let mut rng = SplitMix64::new(seed);
    if mode == Mode::Solve
        && rhs
            .as_ref()
            .is_some_and(|v| v.iter().all(|x| *x == Uint::ZERO))
    {
        return Ok(Answer {
            vector: vec![BigUint::zero(); matrix.columns],
            attempts: 0,
        });
    }
    for attempt in 1..=attempts {
        control.check()?;
        let mut operator = Operator {
            matrix,
            diagonal: (matrix.rows() != matrix.columns).then(|| {
                (0..matrix.rows())
                    .map(|_| random(&f, modulus, &mut rng, true))
                    .collect()
            }),
            scratch: vec![Uint::ZERO; matrix.rows()],
        };
        let u: Vec<_> = (0..matrix.columns)
            .map(|_| random(&f, modulus, &mut rng, false))
            .collect();
        let v = rhs.clone().unwrap_or_else(|| {
            (0..matrix.columns)
                .map(|_| random(&f, modulus, &mut rng, false))
                .collect()
        });
        let mut state = v.clone();
        let mut next = state.clone();
        let mut sequence = Vec::with_capacity(2 * matrix.columns);
        for i in 0..2 * matrix.columns {
            control.check()?;
            sequence.push(dot(&f, &u, &state));
            if i + 1 == 2 * matrix.columns {
                break;
            }
            operator.apply(&state, &mut next, control)?;
            std::mem::swap(&mut state, &mut next);
        }
        let polynomial = minimal(&f, &sequence, control)?;
        drop((state, next, sequence, u));
        if (mode == Mode::Solve) == (polynomial[0] == Uint::ZERO) {
            continue;
        }
        let mut vector = tail(&mut operator, &polynomial, &v, control)?;
        if mode == Mode::Solve {
            let scale = f.neg(
                f.inverse(polynomial[0])
                    .ok_or("noninvertible recurrence constant")?,
            );
            for x in &mut vector {
                *x = f.mul(*x, scale);
            }
        }
        let mut residual = vec![Uint::ZERO; matrix.rows()];
        matrix.apply(&vector, &mut residual, false, control)?;
        let valid = match mode {
            Mode::Solve => Some(&residual) == rhs.as_ref(),
            Mode::Kernel => {
                vector.iter().any(|x| *x != Uint::ZERO) && residual.iter().all(|x| *x == Uint::ZERO)
            }
        };
        if valid {
            return Ok(Answer {
                vector: vector.iter().map(|x| f.decode(*x)).collect(),
                attempts: attempt,
            });
        }
    }
    Err("Wiedemann attempts exhausted without a verified result; this does not prove inconsistency or full rank".into())
}

#[cfg(test)]
mod tests;
