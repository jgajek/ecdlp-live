//! Exact scalar/block conjugate directions and Wiedemann with sparse storage.
//! Every randomized answer is checked; an exhausted search proves nothing about rank.
mod block;
mod conjugate;
mod filter;
mod parallel;
pub(super) mod rank;
mod vectors;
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
use vectors::dot;

pub(super) struct Control {
    deadline: Instant,
    stop: Arc<AtomicBool>,
    pub applications: u64,
    block_size: usize,
    pool: Option<rayon::ThreadPool>,
    #[cfg(test)]
    parallel_start_gate: Option<Arc<std::sync::Barrier>>,
}
impl Control {
    pub(in crate::sieve) fn thread_limit(&self) -> usize {
        self.pool
            .as_ref()
            .map_or(1, rayon::ThreadPool::current_num_threads)
    }
    /// Bounded independent replay tasks, sharing this command's pool and stop.
    /// Error strings are transported from workers; boxed errors stay local.
    pub(in crate::sieve) fn run_workers(
        &self,
        count: usize,
        operation: impl Fn(usize) -> std::result::Result<(), String> + Sync,
    ) -> Result<()> {
        if count == 0 || count > self.thread_limit() {
            return Err("replay task count exceeds the configured CPU budget".into());
        }
        self.check()?;
        let apply = |index| -> std::result::Result<(), String> {
            self.check().map_err(|e| e.to_string())?;
            operation(index)?;
            self.check().map_err(|e| e.to_string())
        };
        let result = if let Some(pool) = &self.pool {
            use rayon::prelude::*;
            pool.install(|| (0..count).into_par_iter().try_for_each(apply))
        } else {
            (0..count).try_for_each(apply)
        };
        result.map_err(|message| -> Box<dyn std::error::Error> { message.into() })?;
        self.check()
    }
    pub(in crate::sieve) fn deadline(&self) -> Instant {
        self.deadline
    }
    /// Start a fresh bounded target budget after a verified precomputation
    /// was intentionally loaded before the signed beacon became available.
    pub(in crate::sieve) fn reset_deadline(&mut self, seconds: u64) -> Result<()> {
        self.deadline = Instant::now() + std::time::Duration::from_secs(seconds);
        self.check()
    }
    pub(in crate::sieve) fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }
    pub fn new(deadline: Instant, stop: Arc<AtomicBool>) -> Self {
        Self {
            deadline,
            stop,
            applications: 0,
            block_size: 1,
            pool: None,
            #[cfg(test)]
            parallel_start_gate: None,
        }
    }
    pub(in crate::sieve) fn set_threads(&mut self, threads: usize) -> Result<()> {
        if !(1..=256).contains(&threads) {
            return Err("native sparse thread count must be between one and 256".into());
        }
        self.check()?;
        self.pool = if threads == 1 {
            None
        } else {
            Some(
                rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .thread_name(|i| format!("ecdlp-sparse-{i}"))
                    .build()?,
            )
        };
        self.check()
    }
    pub(in crate::sieve) fn set_block_size(&mut self, size: usize) -> Result<()> {
        if !(1..=16).contains(&size) {
            return Err("native sparse block size must be between one and sixteen".into());
        }
        self.block_size = size;
        Ok(())
    }
    pub(in crate::sieve) fn check(&self) -> Result<()> {
        if self.cancelled() {
            return Err(
                "native sieve computation stopped before a verified result; no certificate written"
                    .into(),
            );
        }
        Ok(())
    }
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || Instant::now() >= self.deadline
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
    transpose: std::sync::OnceLock<parallel::Transpose<L>>,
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
            transpose: std::sync::OnceLock::new(),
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
                    let scalar = f.encode(&row[i].1.residue(modulus)?);
                    value = f.add(value, scalar);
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
        let (source, target) = if transpose {
            (self.rows(), self.columns)
        } else {
            (self.columns, self.rows())
        };
        if input.len() != source || out.len() != target {
            return Err("invalid sparse vector dimensions".into());
        }
        out.fill(Uint::ZERO);
        if self.apply_parallel(input, out, 1, transpose, control)? {
            control.applications = control
                .applications
                .checked_add(1)
                .ok_or("matrix application counter overflow")?;
            return Ok(());
        }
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
                let target = if transpose {
                    &mut out[col]
                } else {
                    &mut out[row]
                };
                *target = if self.values[entry] == self.f.one {
                    self.f.add(*target, input)
                } else if self.values[entry] == negative_one {
                    self.f.sub(*target, input)
                } else {
                    self.f.add(*target, self.f.mul(self.values[entry], input))
                };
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
            if diagonal.len() != self.scratch.len() {
                return Err("operator diagonal dimensions differ".into());
            }
            vectors::update(&mut self.scratch, 1, 1, control, |base, part| {
                for (i, x) in part.iter_mut().enumerate() {
                    *x = self.matrix.f.mul(*x, diagonal[base + i]);
                }
            })?;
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
        discrepancy = f.add(
            discrepancy,
            vectors::dot_reverse(f, &c[1..degree + 1], &sequence[t - degree..t], control)?,
        );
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
        vectors::update(
            &mut c[shift..shift + b.len()],
            1,
            1,
            control,
            |base, part| {
                for (i, x) in part.iter_mut().enumerate() {
                    *x = f.sub(*x, f.mul(scale, b[base + i]));
                }
            },
        )?;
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
        vectors::update(&mut out, 1, 1, control, |base, part| {
            for (i, x) in part.iter_mut().enumerate() {
                *x = f.mul(leading, v[base + i]);
            }
        })?;
    }
    for &coefficient in polynomial[1..polynomial.len() - 1].iter().rev() {
        operator.apply(&out, &mut next, control)?;
        if coefficient != Uint::ZERO {
            vectors::update(&mut next, 1, 1, control, |base, part| {
                for (i, x) in part.iter_mut().enumerate() {
                    let value = v[base + i];
                    *x = f.add(
                        *x,
                        if coefficient == f.one {
                            value
                        } else {
                            f.mul(coefficient, value)
                        },
                    );
                }
            })?;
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
        return solve_core(&matrix, rhs, modulus, mode, attempts, seed, control);
    }
    let reduced = filter::reduce(&matrix, rhs.as_deref(), control)?;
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
        let answer = solve_core(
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
fn solve_core<const L: usize>(
    matrix: &Matrix<L>,
    rhs: Option<Vec<Uint<L>>>,
    modulus: &BigUint,
    mode: Mode,
    attempts: u32,
    seed: u64,
    control: &mut Control,
) -> Result<Answer> {
    let mut spent = 0;
    if mode == Mode::Solve && control.block_size > 1 {
        let right = rhs
            .as_deref()
            .ok_or("affine solve requires a right-hand side")?;
        let outcome = block::solve(matrix, right, modulus, seed, control)?;
        eprintln!(
            "Sparse block search: {}",
            serde_json::to_string(&outcome.stats)?
        );
        if let Some(answer) = outcome.answer {
            return Ok(answer);
        }
        spent = 1;
        if attempts <= spent {
            return Err(
                "block Krylov search exhausted its attempt budget without a verified result".into(),
            );
        }
        eprintln!(
            "Sparse search: block Krylov breakdown; using the remaining scalar attempt budget"
        );
    }
    let attempts = attempts - spent;
    // Reserve the rest of the attempt budget for the established Wiedemann
    // route. A finite-field CG breakdown is not an inconsistency/rank proof.
    if mode == Mode::Solve && attempts > 1 {
        let right = rhs
            .as_deref()
            .ok_or("affine solve requires a right-hand side")?;
        if let Some(answer) = conjugate::solve(matrix, right, modulus, seed, control)? {
            eprintln!("Sparse search: conjugate gradients verified the original affine system");
            return Ok(Answer {
                attempts: answer.attempts + spent,
                ..answer
            });
        }
        eprintln!("Sparse search: conjugate gradients did not certify a result; using Wiedemann");
        let mut answer = wiedemann_core(
            matrix,
            rhs,
            modulus,
            mode,
            attempts - 1,
            seed ^ 0x7769_6564_656d_616e,
            control,
        )?;
        answer.attempts += 1 + spent;
        return Ok(answer);
    }
    let mut answer = wiedemann_core(matrix, rhs, modulus, mode, attempts, seed, control)?;
    answer.attempts += spent;
    Ok(answer)
}
fn wiedemann_core<const L: usize>(
    matrix: &Matrix<L>,
    rhs: Option<Vec<Uint<L>>>,
    modulus: &BigUint,
    mode: Mode,
    attempts: u32,
    seed: u64,
    control: &mut Control,
) -> Result<Answer> {
    if mode != Mode::Solve || matrix.rows() == matrix.columns {
        return search(
            matrix,
            rhs,
            modulus,
            mode,
            control,
            SearchPlan {
                attempts,
                seed,
                required_nonzero: None,
            },
        );
    }
    let rhs = rhs.ok_or("affine solve requires a right-hand side")?;
    if rhs.len() != matrix.rows() {
        return Err("affine right-hand side dimension mismatch".into());
    }
    if rhs.iter().all(|&x| x == Uint::ZERO) {
        return Ok(Answer {
            vector: vec![BigUint::zero(); matrix.columns],
            attempts: 0,
        });
    }
    // [A|-b] (y,t)=0 only represents an affine solution when t is nonzero.
    // A null vector with t=0 is never accepted as a solution of A*x=b.
    let mut augmented = Matrix {
        transpose: std::sync::OnceLock::new(),
        f: matrix.f,
        columns: matrix.columns + 1,
        offsets: vec![0],
        indices: Vec::with_capacity(matrix.indices.len() + matrix.rows()),
        values: Vec::with_capacity(matrix.values.len() + matrix.rows()),
    };
    for (row, &b) in rhs.iter().enumerate() {
        control.check()?;
        let range = matrix.offsets[row]..matrix.offsets[row + 1];
        augmented
            .indices
            .extend_from_slice(&matrix.indices[range.clone()]);
        augmented.values.extend_from_slice(&matrix.values[range]);
        if b != Uint::ZERO {
            augmented.indices.push(matrix.columns);
            augmented.values.push(matrix.f.neg(b));
        }
        augmented.offsets.push(augmented.indices.len());
    }
    let answer = search(
        &augmented,
        None,
        modulus,
        Mode::Kernel,
        control,
        SearchPlan {
            attempts,
            seed,
            required_nonzero: Some(matrix.columns),
        },
    )?;
    let scale = matrix
        .f
        .inverse(matrix.f.encode(&answer.vector[matrix.columns]))
        .ok_or("zero affine homogenizing coordinate")?;
    let vector: Vec<_> = answer.vector[..matrix.columns]
        .iter()
        .map(|x| matrix.f.mul(matrix.f.encode(x), scale))
        .collect();
    let mut residual = vec![Uint::ZERO; matrix.rows()];
    matrix.apply(&vector, &mut residual, false, control)?;
    if residual != rhs {
        return Err("rectangular affine reconstruction failed the original residual".into());
    }
    Ok(Answer {
        vector: vector.into_iter().map(|x| matrix.f.decode(x)).collect(),
        attempts: answer.attempts,
    })
}
struct SearchPlan {
    attempts: u32,
    seed: u64,
    required_nonzero: Option<usize>,
}
fn search<const L: usize>(
    matrix: &Matrix<L>,
    rhs: Option<Vec<Uint<L>>>,
    modulus: &BigUint,
    mode: Mode,
    control: &mut Control,
    plan: SearchPlan,
) -> Result<Answer> {
    control.check()?;
    let f = matrix.f;
    let mut rng = SplitMix64::new(plan.seed);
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
    for attempt in 1..=plan.attempts {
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
            sequence.push(dot(&f, &u, &state, control)?);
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
            vectors::update(&mut vector, 1, 1, control, |_, part| {
                for x in part {
                    *x = f.mul(*x, scale);
                }
            })?;
        }
        let mut residual = vec![Uint::ZERO; matrix.rows()];
        matrix.apply(&vector, &mut residual, false, control)?;
        let valid = match mode {
            Mode::Solve => Some(&residual) == rhs.as_ref(),
            Mode::Kernel => {
                vector.iter().any(|x| *x != Uint::ZERO) && residual.iter().all(|x| *x == Uint::ZERO)
            }
        };
        if valid
            && plan
                .required_nonzero
                .is_none_or(|i| vector[i] != Uint::ZERO)
        {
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
