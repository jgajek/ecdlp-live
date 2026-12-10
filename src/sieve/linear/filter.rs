//! Exact degree-one/two/three column elimination with bounded fill and reverse lifting.
use super::*;
use serde::Serialize;
use std::collections::{HashSet, VecDeque};

// Degree-three merges may increase live nonzeros. Limit that growth to twice
// the input and retain the exact remaining core when a merge would exceed it.
// Reconstruction history has its own bound.
const MAX_TRACE: usize = 4_000_000;
const MAX_MERGED_ROW: usize = 4096;
type Row<const L: usize> = Vec<(usize, Uint<L>)>;

struct Pivot<const L: usize> {
    column: usize,
    coefficient: Uint<L>,
    rhs: Uint<L>,
    others: Row<L>,
}
#[derive(Serialize)]
pub(super) struct Stats {
    pub used: bool,
    original_rows: usize,
    original_columns: usize,
    original_nonzeros: usize,
    core_rows: usize,
    core_columns: usize,
    core_nonzeros: usize,
    singletons: usize,
    degree_two: usize,
    degree_three: usize,
    zero_rows: usize,
    free_columns: usize,
    trace_coefficients: usize,
    trace_limit_reached: bool,
    peak_nonzeros: usize,
    fill_limit_reached: bool,
}
pub(super) struct Reduced<const L: usize> {
    pub matrix: Matrix<L>,
    pub rhs: Option<Vec<Uint<L>>>,
    pub stats: Stats,
    original_columns: usize,
    columns: Vec<usize>,
    free: Vec<usize>,
    pivots: Vec<Pivot<L>>,
}

fn scale<const L: usize>(f: &Field<L>, a: Uint<L>, b: Uint<L>) -> Uint<L> {
    if a == f.one {
        b
    } else if a == f.neg(f.one) {
        f.neg(b)
    } else {
        f.mul(a, b)
    }
}
// a*other - b*pivot: the pivot column cancels without modular division.
fn merge<const L: usize>(
    f: &Field<L>,
    pivot: &Row<L>,
    other: &Row<L>,
    a: Uint<L>,
    b: Uint<L>,
) -> Row<L> {
    let mut row = Vec::with_capacity(pivot.len() + other.len());
    let (mut i, mut j) = (0, 0);
    while i < pivot.len() || j < other.len() {
        let column = match (pivot.get(i), other.get(j)) {
            (Some(x), Some(y)) => x.0.min(y.0),
            (Some(x), None) => x.0,
            (None, Some(y)) => y.0,
            (None, None) => unreachable!(),
        };
        let mut value = Uint::ZERO;
        if i < pivot.len() && pivot[i].0 == column {
            value = f.neg(scale(f, b, pivot[i].1));
            i += 1;
        }
        if j < other.len() && other[j].0 == column {
            value = f.add(value, scale(f, a, other[j].1));
            j += 1;
        }
        if value != Uint::ZERO {
            row.push((column, value));
        }
    }
    row
}

pub(super) fn reduce<const L: usize>(
    matrix: &Matrix<L>,
    rhs: Option<&[Uint<L>]>,
    control: &Control,
) -> Result<Reduced<L>> {
    reduce_with_limits(matrix, rhs, control, MAX_TRACE, MAX_MERGED_ROW, 3)
}
pub(super) fn reduce_legacy<const L: usize>(
    matrix: &Matrix<L>,
    rhs: Option<&[Uint<L>]>,
    control: &Control,
) -> Result<Reduced<L>> {
    reduce_with_limits(matrix, rhs, control, MAX_TRACE, MAX_MERGED_ROW, 2)
}
fn reduce_with_limits<const L: usize>(
    matrix: &Matrix<L>,
    rhs: Option<&[Uint<L>]>,
    control: &Control,
    trace_limit: usize,
    row_limit: usize,
    max_degree: usize,
) -> Result<Reduced<L>> {
    control.check()?;
    let f = matrix.f;
    let mut rows: Vec<Option<Row<L>>> = (0..matrix.rows())
        .map(|r| {
            Some(
                (matrix.offsets[r]..matrix.offsets[r + 1])
                    .map(|i| (matrix.indices[i], matrix.values[i]))
                    .collect(),
            )
        })
        .collect();
    let mut constants = rhs.map_or_else(|| vec![Uint::ZERO; matrix.rows()], |v| v.to_vec());
    let mut incidence = vec![HashSet::new(); matrix.columns];
    let mut stats = Stats {
        used: true,
        original_rows: matrix.rows(),
        original_columns: matrix.columns,
        original_nonzeros: matrix.indices.len(),
        core_rows: 0,
        core_columns: 0,
        core_nonzeros: 0,
        singletons: 0,
        degree_two: 0,
        degree_three: 0,
        zero_rows: 0,
        free_columns: 0,
        trace_coefficients: 0,
        trace_limit_reached: false,
        peak_nonzeros: matrix.indices.len(),
        fill_limit_reached: false,
    };
    for (r, row) in rows.iter_mut().enumerate() {
        control.check()?;
        if row.as_ref().unwrap().is_empty() {
            if constants[r] != Uint::ZERO {
                return Err("sparse filter found an inconsistent zero row".into());
            }
            *row = None;
            stats.zero_rows += 1;
        } else {
            for &(column, _) in row.as_ref().unwrap() {
                incidence[column].insert(r);
            }
        }
    }
    let mut queue: VecDeque<_> = (0..matrix.columns).collect();
    let mut queued = vec![true; matrix.columns];
    let mut eliminated = vec![false; matrix.columns];
    let mut pivots = Vec::new();
    let mut live_nonzeros = matrix.indices.len();
    let fill_limit = live_nonzeros.saturating_mul(2);
    while let Some(column) = queue.pop_front() {
        control.check()?;
        queued[column] = false;
        if eliminated[column]
            || incidence[column].is_empty()
            || incidence[column].len() > max_degree
        {
            continue;
        }
        let mut affected: Vec<_> = incidence[column].iter().copied().collect();
        affected.sort_unstable_by_key(|&r| (rows[r].as_ref().unwrap().len(), r));
        let pivot_id = affected[0];
        let pivot = rows[pivot_id].as_ref().unwrap();
        if stats.trace_coefficients + pivot.len() - 1 > trace_limit {
            stats.trace_limit_reached = true;
            continue;
        }
        let a = pivot[pivot.binary_search_by_key(&column, |x| x.0).unwrap()].1;
        // Compute every replacement before touching the journal. A degree-three
        // elimination must either replace both other rows or leave all three
        // original equations intact.
        let mut replacements = Vec::with_capacity(affected.len() - 1);
        let mut next_nonzeros = live_nonzeros - pivot.len();
        if affected.len() > 1 && pivot.len() > row_limit {
            continue;
        }
        let mut too_wide = false;
        for &other_id in &affected[1..] {
            let other = rows[other_id].as_ref().unwrap();
            if other.len() > row_limit {
                too_wide = true;
                break;
            }
            let b = other[other.binary_search_by_key(&column, |x| x.0).unwrap()].1;
            let merged = merge(&f, pivot, other, a, b);
            if merged.len() > row_limit {
                too_wide = true;
                break;
            }
            let constant = f.sub(
                scale(&f, a, constants[other_id]),
                scale(&f, b, constants[pivot_id]),
            );
            if merged.is_empty() && constant != Uint::ZERO {
                return Err(
                    "sparse filter found an inconsistent zero row after elimination".into(),
                );
            }
            next_nonzeros = next_nonzeros - other.len() + merged.len();
            replacements.push((other_id, merged, constant));
        }
        if too_wide {
            continue;
        }
        if next_nonzeros > fill_limit {
            stats.fill_limit_reached = true;
            continue;
        }
        let mut pivot = rows[pivot_id].take().unwrap();
        let mut touched: Vec<_> = pivot.iter().map(|&(c, _)| c).collect();
        for &(c, _) in &pivot {
            incidence[c].remove(&pivot_id);
        }
        for (other_id, merged, constant) in replacements {
            for &(c, _) in rows[other_id].as_ref().unwrap() {
                incidence[c].remove(&other_id);
                touched.push(c);
            }
            constants[other_id] = constant;
            for &(c, _) in &merged {
                incidence[c].insert(other_id);
                touched.push(c);
            }
            if merged.is_empty() {
                rows[other_id] = None;
                stats.zero_rows += 1;
            } else {
                rows[other_id] = Some(merged);
            }
        }
        if affected.len() == 1 {
            stats.singletons += 1;
        } else if affected.len() == 2 {
            stats.degree_two += 1;
        } else {
            stats.degree_three += 1;
        }
        live_nonzeros = next_nonzeros;
        stats.peak_nonzeros = stats.peak_nonzeros.max(live_nonzeros);
        pivot.remove(pivot.binary_search_by_key(&column, |x| x.0).unwrap());
        stats.trace_coefficients += pivot.len();
        pivots.push(Pivot {
            column,
            coefficient: a,
            rhs: constants[pivot_id],
            others: pivot,
        });
        eliminated[column] = true;
        for c in touched {
            if !eliminated[c] && !queued[c] && incidence[c].len() <= max_degree {
                queued[c] = true;
                queue.push_back(c);
            }
        }
    }
    let columns: Vec<_> = (0..matrix.columns)
        .filter(|&c| !eliminated[c] && !incidence[c].is_empty())
        .collect();
    let free: Vec<_> = (0..matrix.columns)
        .filter(|&c| !eliminated[c] && incidence[c].is_empty())
        .collect();
    let mut remap = vec![usize::MAX; matrix.columns];
    for (i, &c) in columns.iter().enumerate() {
        remap[c] = i;
    }
    let mut core = Matrix {
        f,
        columns: columns.len(),
        offsets: vec![0],
        indices: vec![],
        values: vec![],
        transpose: std::sync::OnceLock::new(),
    };
    let mut core_rhs = Vec::new();
    for (r, row) in rows.into_iter().enumerate() {
        control.check()?;
        if let Some(row) = row {
            for (c, value) in row {
                core.indices.push(remap[c]);
                core.values.push(value);
            }
            core.offsets.push(core.indices.len());
            core_rhs.push(constants[r]);
        }
    }
    stats.core_rows = core.rows();
    stats.core_columns = core.columns;
    stats.core_nonzeros = core.indices.len();
    stats.free_columns = free.len();
    Ok(Reduced {
        matrix: core,
        rhs: rhs.map(|_| core_rhs),
        stats,
        original_columns: matrix.columns,
        columns,
        free,
        pivots,
    })
}

impl<const L: usize> Reduced<L> {
    pub fn rank_pivots(&self) -> usize {
        self.pivots.len()
    }
    pub fn free_column(&self) -> Option<usize> {
        self.free.first().copied()
    }
    pub fn lift(
        &self,
        core: &[Uint<L>],
        free: Option<usize>,
        control: &Control,
    ) -> Result<Vec<Uint<L>>> {
        control.check()?;
        if core.len() != self.columns.len() || free.is_some_and(|c| !self.free.contains(&c)) {
            return Err("invalid filtered reconstruction dimensions or free variable".into());
        }
        let f = self.matrix.f;
        let mut vector = vec![Uint::ZERO; self.original_columns];
        for (&c, &value) in self.columns.iter().zip(core) {
            vector[c] = value;
        }
        if let Some(c) = free {
            vector[c] = f.one;
        }
        // One inversion for all pivots. No per-pivot modular division is needed
        // during elimination or during reverse reconstruction.
        let mut products = Vec::with_capacity(self.pivots.len() + 1);
        products.push(f.one);
        for pivot in &self.pivots {
            control.check()?;
            products.push(f.mul(*products.last().unwrap(), pivot.coefficient));
        }
        let mut inverse = f
            .inverse(*products.last().unwrap())
            .ok_or("noninvertible filter pivot product")?;
        for (i, pivot) in self.pivots.iter().enumerate().rev() {
            control.check()?;
            let individual = f.mul(inverse, products[i]);
            inverse = f.mul(inverse, pivot.coefficient);
            let mut value = pivot.rhs;
            for &(c, coefficient) in &pivot.others {
                value = f.sub(value, scale(&f, coefficient, vector[c]));
            }
            vector[pivot.column] = f.mul(value, individual);
        }
        Ok(vector)
    }
}

#[cfg(test)]
mod tests;
