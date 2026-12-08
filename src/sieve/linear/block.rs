//! Block conjugate directions over odd finite fields, with exact deflation.
//! The three-term A-orthogonal recurrence retains linear block storage. A
//! degenerate Gram form is a breakdown, never evidence of rank or consistency.
use super::*;
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone)]
struct Block<const L: usize> {
    rows: usize,
    width: usize,
    data: Vec<Uint<L>>,
}
#[derive(Clone, Copy)]
struct View<'a, const L: usize> {
    rows: usize,
    width: usize,
    data: &'a [Uint<L>],
}
impl<const L: usize> Block<L> {
    fn view(&self) -> View<'_, L> {
        View {
            rows: self.rows,
            width: self.width,
            data: &self.data,
        }
    }
    fn zero(rows: usize, width: usize) -> Self {
        Self {
            rows,
            width,
            data: vec![Uint::ZERO; rows * width],
        }
    }
    fn reset(&mut self, rows: usize, width: usize) {
        self.rows = rows;
        self.width = width;
        self.data.resize(rows * width, Uint::ZERO);
        self.data.fill(Uint::ZERO);
    }
    fn select(&mut self, columns: &[usize]) {
        let width = columns.len();
        // Increasing selected indices make forward in-place compaction safe.
        for row in 0..self.rows {
            for (j, &column) in columns.iter().enumerate() {
                self.data[row * width + j] = self.data[row * self.width + column];
            }
        }
        self.width = width;
        self.data.truncate(self.rows * width);
    }
}

impl<const L: usize> Matrix<L> {
    fn apply_block(
        &self,
        input: &Block<L>,
        out: &mut Block<L>,
        transpose: bool,
        control: &mut Control,
    ) -> Result<()> {
        control.check()?;
        let (source, target) = if transpose {
            (self.rows(), self.columns)
        } else {
            (self.columns, self.rows())
        };
        if input.rows != source || input.width == 0 || input.width > 16 {
            return Err("invalid sparse block dimensions".into());
        }
        out.reset(target, input.width);
        let width = input.width;
        if self.apply_parallel(&input.data, &mut out.data, width, transpose, control)? {
            control.applications = control
                .applications
                .checked_add(width as u64)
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
                let (from, to) = if transpose {
                    (row * width, col * width)
                } else {
                    (col * width, row * width)
                };
                let value = self.values[entry];
                let source = &input.data[from..from + width];
                let target = &mut out.data[to..to + width];
                if value == self.f.one {
                    for (out, &v) in target.iter_mut().zip(source) {
                        *out = self.f.add(*out, v);
                    }
                } else if value == negative_one {
                    for (out, &v) in target.iter_mut().zip(source) {
                        *out = self.f.sub(*out, v);
                    }
                } else {
                    for (out, &v) in target.iter_mut().zip(source) {
                        *out = self.f.add(*out, self.f.mul(value, v));
                    }
                }
            }
        }
        // Preserve the existing certificate's vector-equivalent counter.
        control.applications = control
            .applications
            .checked_add(width as u64)
            .ok_or("matrix application counter overflow")?;
        Ok(())
    }
}

struct Normal<'a, const L: usize> {
    matrix: &'a Matrix<L>,
    dual: bool,
    diagonal: Vec<Uint<L>>,
    scratch: Block<L>,
}
impl<const L: usize> Normal<'_, L> {
    fn apply(
        &mut self,
        input: &Block<L>,
        output: &mut Block<L>,
        control: &mut Control,
    ) -> Result<()> {
        self.matrix
            .apply_block(input, &mut self.scratch, self.dual, control)?;
        if self.diagonal.len() != self.scratch.rows {
            return Err("block operator diagonal dimensions differ".into());
        }
        vectors::update(
            &mut self.scratch.data,
            input.width,
            input.width,
            control,
            |base, part| {
                for (row, values) in part.chunks_exact_mut(input.width).enumerate() {
                    for value in values {
                        *value = self.matrix.f.mul(*value, self.diagonal[base + row]);
                    }
                }
            },
        )?;
        self.matrix
            .apply_block(&self.scratch, output, !self.dual, control)
    }
}

fn gram<const L: usize>(
    a: &Block<L>,
    b: &Block<L>,
    f: &Field<L>,
    control: &Control,
) -> Result<Vec<Uint<L>>> {
    gram_inner(a.view(), b.view(), f, control, false)
}
fn symmetric_gram<const L: usize>(
    a: &Block<L>,
    b: &Block<L>,
    f: &Field<L>,
    control: &Control,
) -> Result<Vec<Uint<L>>> {
    if a.width != b.width {
        return Err("symmetric Gram width mismatch".into());
    }
    gram_inner(a.view(), b.view(), f, control, true)
}
fn gram_inner<const L: usize>(
    a: View<'_, L>,
    b: View<'_, L>,
    f: &Field<L>,
    control: &Control,
    symmetric: bool,
) -> Result<Vec<Uint<L>>> {
    control.check()?;
    if a.rows != b.rows
        || a.width > 16
        || b.width > 16
        || a.rows.checked_mul(a.width) != Some(a.data.len())
        || b.rows.checked_mul(b.width) != Some(b.data.len())
        || (symmetric && a.width != b.width)
    {
        return Err("block Gram row mismatch".into());
    }
    let mut out = vec![Uint::ZERO; a.width * b.width];
    if let Some(pool) = control
        .pool
        .as_ref()
        .filter(|_| a.rows.saturating_mul(a.width * b.width) >= 4096)
    {
        let result = pool.install(|| {
            (0..a.rows.div_ceil(32))
                .into_par_iter()
                .try_fold(
                    || vec![Uint::ZERO; out.len()],
                    |mut sums, chunk| -> std::result::Result<_, ()> {
                        if control.cancelled() {
                            return Err(());
                        }
                        for row in chunk * 32..((chunk + 1) * 32).min(a.rows) {
                            for i in 0..a.width {
                                for j in if symmetric { i } else { 0 }..b.width {
                                    let at = i * b.width + j;
                                    sums[at] = f.add(
                                        sums[at],
                                        f.mul(a.data[row * a.width + i], b.data[row * b.width + j]),
                                    );
                                }
                            }
                        }
                        Ok(sums)
                    },
                )
                .try_reduce(
                    || vec![Uint::ZERO; out.len()],
                    |mut sums, right| {
                        for (sum, value) in sums.iter_mut().zip(right) {
                            *sum = f.add(*sum, value)
                        }
                        Ok(sums)
                    },
                )
        });
        out = result.map_err(|()| {
            "native sieve computation stopped before a verified result; no certificate written"
        })?;
        control.check()?;
    } else {
        for row in 0..a.rows {
            if row % 256 == 0 {
                control.check()?;
            }
            for i in 0..a.width {
                for j in if symmetric { i } else { 0 }..b.width {
                    let at = i * b.width + j;
                    out[at] = f.add(
                        out[at],
                        f.mul(a.data[row * a.width + i], b.data[row * b.width + j]),
                    );
                }
            }
        }
    }
    if symmetric {
        for i in 0..a.width {
            for j in i + 1..b.width {
                out[j * b.width + i] = out[i * b.width + j];
            }
        }
    }
    control.check()?;
    Ok(out)
}
fn inverse<const L: usize>(
    input: &[Uint<L>],
    n: usize,
    f: &Field<L>,
    control: &Control,
) -> Result<Option<Vec<Uint<L>>>> {
    let mut a = input.to_vec();
    let mut out = vec![Uint::ZERO; n * n];
    for i in 0..n {
        out[i * n + i] = f.one;
    }
    for pivot in 0..n {
        control.check()?;
        let Some(row) = (pivot..n).find(|&r| a[r * n + pivot] != Uint::ZERO) else {
            return Ok(None);
        };
        for j in 0..n {
            a.swap(pivot * n + j, row * n + j);
            out.swap(pivot * n + j, row * n + j);
        }
        let inv = f
            .inverse(a[pivot * n + pivot])
            .ok_or("nonzero block pivot is not invertible")?;
        for j in 0..n {
            a[pivot * n + j] = f.mul(a[pivot * n + j], inv);
            out[pivot * n + j] = f.mul(out[pivot * n + j], inv);
        }
        for row in 0..n {
            if row == pivot {
                continue;
            }
            let value = a[row * n + pivot];
            if value == Uint::ZERO {
                continue;
            }
            for j in 0..n {
                a[row * n + j] = f.sub(a[row * n + j], f.mul(value, a[pivot * n + j]));
                out[row * n + j] = f.sub(out[row * n + j], f.mul(value, out[pivot * n + j]));
            }
        }
    }
    Ok(Some(out))
}
fn multiply<const L: usize>(
    a: &[Uint<L>],
    b: &[Uint<L>],
    rows: usize,
    inner: usize,
    columns: usize,
    f: &Field<L>,
) -> Vec<Uint<L>> {
    let mut out = vec![Uint::ZERO; rows * columns];
    for i in 0..rows {
        for k in 0..inner {
            for j in 0..columns {
                out[i * columns + j] = f.add(
                    out[i * columns + j],
                    f.mul(a[i * inner + k], b[k * columns + j]),
                );
            }
        }
    }
    out
}
fn subtract_product<const L: usize>(
    out: &mut Block<L>,
    basis: &Block<L>,
    coefficients: &[Uint<L>],
    f: &Field<L>,
    control: &Control,
) -> Result<()> {
    if out.rows != basis.rows
        || basis.width > 16
        || out.rows.checked_mul(out.width) != Some(out.data.len())
        || basis.rows.checked_mul(basis.width) != Some(basis.data.len())
        || basis.width.checked_mul(out.width) != Some(coefficients.len())
    {
        return Err("block update dimensions differ".into());
    }
    vectors::update(
        &mut out.data,
        out.width,
        basis.width * out.width,
        control,
        |base, part| {
            for (row, values) in part.chunks_exact_mut(out.width).enumerate() {
                for i in 0..basis.width {
                    for (j, value) in values.iter_mut().enumerate() {
                        *value = f.sub(
                            *value,
                            f.mul(
                                basis.data[(base + row) * basis.width + i],
                                coefficients[i * out.width + j],
                            ),
                        );
                    }
                }
            }
        },
    )
}
fn independent<const L: usize>(
    block: &Block<L>,
    f: &Field<L>,
    control: &Control,
) -> Result<Vec<usize>> {
    // Exact column rank, without assuming R^T R detects isotropic vectors.
    let mut basis: Vec<(usize, Vec<Uint<L>>)> = Vec::new();
    let mut selected = Vec::new();
    for column in 0..block.width {
        control.check()?;
        let mut v: Vec<_> = (0..block.rows)
            .map(|i| block.data[i * block.width + column])
            .collect();
        for (pivot, prior) in &basis {
            let scale = v[*pivot];
            for row in *pivot..block.rows {
                if row % 4096 == 0 {
                    control.check()?;
                }
                v[row] = f.sub(v[row], f.mul(scale, prior[row]));
            }
        }
        if let Some(pivot) = v.iter().position(|&v| v != Uint::ZERO) {
            let inv = f.inverse(v[pivot]).ok_or("lost nonzero block rank pivot")?;
            for (row, value) in v.iter_mut().enumerate().skip(pivot) {
                if row % 4096 == 0 {
                    control.check()?;
                }
                *value = f.mul(*value, inv);
            }
            basis.push((pivot, v));
            selected.push(column);
        }
    }
    Ok(selected)
}

#[derive(Default, Serialize)]
pub(super) struct Stats {
    width: usize,
    steps: usize,
    independent_directions: usize,
    deflations: usize,
    block_scans: u64,
    equivalent_applications: u64,
    verified: bool,
}
pub(super) struct Outcome {
    pub answer: Option<Answer>,
    pub stats: Stats,
}
fn krylov<const L: usize>(
    operator: &mut Normal<L>,
    right: &[Uint<L>],
    rng: &mut SplitMix64,
    modulus: &BigUint,
    control: &mut Control,
    stats: &mut Stats,
    mut observe: impl FnMut(&Block<L>, &Block<L>),
) -> Result<Option<Vec<Uint<L>>>> {
    let f = operator.matrix.f;
    let n = right.len();
    let width = control.block_size.min(n).max(1);
    let mut x = vec![Uint::ZERO; n];
    let mut residual = right.to_vec();
    if residual.iter().all(|&v| v == Uint::ZERO) {
        return Ok(Some(x));
    }
    let mut direction = Block::zero(n, width);
    for (row, &b) in right.iter().enumerate() {
        if row % 256 == 0 {
            control.check()?;
        }
        direction.data[row * width] = b;
        for lane in 1..width {
            direction.data[row * width + lane] = random(&f, modulus, rng, false);
        }
    }
    let mut product = Block::zero(n, width);
    let mut prior = Block::zero(n, 0);
    let mut prior_product = Block::zero(n, 0);
    let mut next = Block::zero(n, width);
    let mut prior_inverse = Vec::new();
    while stats.independent_directions < n {
        control.check()?;
        operator.apply(&direction, &mut product, control)?;
        stats.block_scans += 2;
        let d = symmetric_gram(&direction, &product, &f, control)?;
        let inverse = match inverse(&d, direction.width, &f, control)? {
            Some(inv) => inv,
            None => {
                let selected = independent(&direction, &f, control)?;
                if selected.is_empty() || selected.len() == direction.width {
                    return Ok(None);
                }
                direction.select(&selected);
                product.select(&selected);
                stats.deflations += 1;
                let d = symmetric_gram(&direction, &product, &f, control)?;
                let Some(inv) = inverse(&d, direction.width, &f, control)? else {
                    return Ok(None);
                };
                inv
            }
        };
        let size = direction.width;
        if stats.independent_directions + size > n {
            return Ok(None);
        }
        observe(&direction, &product);
        let c = gram_inner(
            direction.view(),
            View {
                rows: n,
                width: 1,
                data: right,
            },
            &f,
            control,
            false,
        )?;
        let alpha = multiply(&inverse, &c, size, size, 1, &f);
        vectors::update_pair(
            &mut x,
            &mut residual,
            2 * size,
            control,
            |base, x, residual| {
                for (row, (x, residual)) in x.iter_mut().zip(residual).enumerate() {
                    for (i, &a) in alpha.iter().enumerate() {
                        *x = f.add(*x, f.mul(direction.data[(base + row) * size + i], a));
                        *residual =
                            f.sub(*residual, f.mul(product.data[(base + row) * size + i], a));
                    }
                }
            },
        )?;
        stats.steps += 1;
        stats.independent_directions += size;
        if residual.iter().all(|&v| v == Uint::ZERO) {
            return Ok(Some(x));
        }
        if stats.independent_directions == n {
            break;
        }
        next.rows = n;
        next.width = size;
        next.data.clone_from(&product.data);
        let square = symmetric_gram(&product, &product, &f, control)?;
        let rotation = multiply(&inverse, &square, size, size, size, &f);
        subtract_product(&mut next, &direction, &rotation, &f, control)?;
        if prior.width > 0 {
            let cross = gram(&prior_product, &product, &f, control)?;
            let rotation = multiply(&prior_inverse, &cross, prior.width, prior.width, size, &f);
            subtract_product(&mut next, &prior, &rotation, &f, control)?;
        }
        std::mem::swap(&mut prior, &mut direction);
        std::mem::swap(&mut direction, &mut next);
        std::mem::swap(&mut prior_product, &mut product);
        prior_inverse = inverse;
    }
    Ok(None)
}

pub(super) fn solve<const L: usize>(
    matrix: &Matrix<L>,
    rhs: &[Uint<L>],
    modulus: &BigUint,
    seed: u64,
    control: &mut Control,
) -> Result<Outcome> {
    control.check()?;
    if rhs.len() != matrix.rows() {
        return Err("block right-hand side dimension mismatch".into());
    }
    let dual = matrix.rows() < matrix.columns;
    let n = if dual { matrix.rows() } else { matrix.columns };
    let width = control.block_size.min(n).max(1);
    let mut stats = Stats {
        width,
        ..Stats::default()
    };
    let start = control.applications;
    if rhs.iter().all(|&v| v == Uint::ZERO) {
        stats.verified = true;
        return Ok(Outcome {
            answer: Some(Answer {
                vector: vec![BigUint::zero(); matrix.columns],
                attempts: 0,
            }),
            stats,
        });
    }
    let f = matrix.f;
    // Match the scalar CG preconditioner for equal seeds.
    let mut rng = SplitMix64::new(seed ^ 0x636f_6e6a_7567_6174);
    let workspace = if dual { matrix.columns } else { matrix.rows() };
    let diagonal = (0..workspace)
        .map(|_| random(&f, modulus, &mut rng, true))
        .collect::<Vec<_>>();
    let mut operator = Normal {
        matrix,
        dual,
        diagonal,
        scratch: Block::zero(workspace, width),
    };
    let right = if dual {
        rhs.to_vec()
    } else {
        // Reuse the first scalar panel; apply_block resets the full workspace.
        let weighted = &mut operator.scratch.data[..workspace];
        vectors::update(weighted, 1, 1, control, |base, part| {
            for (i, value) in part.iter_mut().enumerate() {
                *value = f.mul(rhs[base + i], operator.diagonal[base + i]);
            }
        })?;
        let mut right = vec![Uint::ZERO; n];
        matrix.apply(weighted, &mut right, true, control)?;
        right
    };
    let candidate = krylov(
        &mut operator,
        &right,
        &mut rng,
        modulus,
        control,
        &mut stats,
        |_, _| {},
    )?;
    let mut answer = None;
    if let Some(x) = candidate {
        let vector = if dual {
            let mut out = vec![Uint::ZERO; matrix.columns];
            matrix.apply(&x, &mut out, true, control)?;
            vectors::update(&mut out, 1, 1, control, |base, part| {
                for (i, value) in part.iter_mut().enumerate() {
                    *value = f.mul(*value, operator.diagonal[base + i]);
                }
            })?;
            out
        } else {
            x
        };
        let mut residual = vec![Uint::ZERO; matrix.rows()];
        matrix.apply(&vector, &mut residual, false, control)?;
        if residual == rhs {
            stats.verified = true;
            answer = Some(Answer {
                vector: vector.into_iter().map(|x| f.decode(x)).collect(),
                attempts: 1,
            });
        }
    }
    stats.equivalent_applications = control.applications - start;
    Ok(Outcome { answer, stats })
}

#[cfg(test)]
mod tests;
