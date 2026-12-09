//! Bounded exact elimination of unresolved connected components.
use super::*;
const MAX_COLUMNS: usize = 128;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reference {
    pub(super) source: usize,
    pub(super) equation: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Block {
    pub columns: Vec<Column>,
    logarithms: Vec<String>,
    pub(super) pivots: Vec<Reference>,
}
fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}
fn solve(
    equations: &[Equation],
    rows: &[usize],
    columns: &[Column],
    known: &BTreeMap<Column, BigUint>,
    modulus: &BigUint,
    control: &linear::Control,
) -> Result<Option<Block>> {
    let n = columns.len();
    let indices: BTreeMap<_, _> = columns.iter().enumerate().map(|(i, c)| (c, i)).collect();
    let mut pivots: Vec<Option<(Vec<BigUint>, Reference)>> = vec![None; n];
    let mut rank = 0;
    for &index in rows {
        control.check()?;
        let equation = &equations[index];
        let mut row = vec![BigUint::zero(); n + 1];
        row[n] = equation.rhs.clone();
        for (column, coefficient) in &equation.terms {
            if let Some(value) = known.get(column) {
                row[n] = (&row[n] + modulus - coefficient * value % modulus) % modulus;
            } else {
                row[*indices
                    .get(column)
                    .ok_or("cycle component omitted an unknown ideal")?] = coefficient.clone();
            }
        }
        let mut inserted = false;
        for j in 0..n {
            if j % 16 == 0 {
                control.check()?;
            }
            if row[j].is_zero() {
                continue;
            }
            if let Some((pivot, _)) = &pivots[j] {
                let multiple = row[j].clone();
                for k in j..=n {
                    row[k] = (&row[k] + modulus - &multiple * &pivot[k] % modulus) % modulus;
                }
            } else {
                let inverse = row[j].modinv(modulus).ok_or("noninvertible cycle pivot")?;
                for value in &mut row[j..] {
                    *value = &*value * &inverse % modulus;
                }
                pivots[j] = Some((
                    row.clone(),
                    Reference {
                        source: equation.source,
                        equation: equation.index,
                    },
                ));
                rank += 1;
                inserted = true;
                break;
            }
        }
        if !inserted && !row[n].is_zero() {
            return Err("cycle equations contradict certified logarithms".into());
        }
        if rank == n {
            break;
        }
    }
    if rank != n {
        return Ok(None);
    }
    let mut values = vec![BigUint::zero(); n];
    for i in (0..n).rev() {
        control.check()?;
        let row = &pivots[i].as_ref().ok_or("missing full-rank cycle pivot")?.0;
        let mut rhs = row[n].clone();
        for j in i + 1..n {
            rhs = (rhs + modulus - &row[j] * &values[j] % modulus) % modulus;
        }
        values[i] = rhs;
    }
    let candidate: BTreeMap<_, _> = columns.iter().zip(&values).collect();
    // Validate every original component equation, not just the pivot subset.
    for &index in rows {
        control.check()?;
        let equation = &equations[index];
        let mut sum = BigUint::zero();
        for (column, coefficient) in &equation.terms {
            let value = known
                .get(column)
                .or_else(|| candidate.get(column).copied())
                .ok_or("incomplete cycle residual")?;
            sum = (sum + coefficient * value) % modulus;
        }
        if sum != equation.rhs {
            return Err("cycle solution fails an original equation".into());
        }
    }
    Ok(Some(Block {
        columns: columns.to_vec(),
        logarithms: values.iter().map(|v| v.to_str_radix(16)).collect(),
        pivots: pivots.into_iter().map(|p| p.unwrap().1).collect(),
    }))
}
pub(super) fn finish(
    equations: &[Equation],
    outcome: &mut Outcome,
    modulus: &BigUint,
    control: &linear::Control,
) -> Result<()> {
    control.check()?;
    let columns: Vec<_> = equations
        .iter()
        .flat_map(|e| e.terms.iter().map(|(c, _)| c))
        .filter(|c| !outcome.logs.contains_key(*c))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if columns.iter().any(|c| c.prime().is_none()) {
        return Err("cycle cannot replace unit normalization".into());
    }
    let indices: BTreeMap<_, _> = columns.iter().enumerate().map(|(i, c)| (c, i)).collect();
    let mut parents: Vec<_> = (0..columns.len()).collect();
    for (i, equation) in equations.iter().enumerate() {
        if i % 64 == 0 {
            control.check()?;
        }
        let unknown: Vec<_> = equation
            .terms
            .iter()
            .filter_map(|(c, _)| indices.get(c).copied())
            .collect();
        if let Some(&first) = unknown.first() {
            for &j in &unknown[1..] {
                let (a, b) = (root(&mut parents, first), root(&mut parents, j));
                if a != b {
                    parents[a.max(b)] = a.min(b);
                }
            }
        }
    }
    let mut components: BTreeMap<usize, Vec<Column>> = BTreeMap::new();
    for (i, column) in columns.iter().enumerate() {
        components
            .entry(root(&mut parents, i))
            .or_default()
            .push(column.clone());
    }
    let mut rows: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, equation) in equations.iter().enumerate() {
        if let Some(j) = equation.terms.iter().find_map(|(c, _)| indices.get(c)) {
            rows.entry(root(&mut parents, *j)).or_default().push(i);
        }
    }
    for (component, columns) in components {
        control.check()?;
        let rows = rows.get(&component).ok_or("missing cycle equations")?;
        if columns.len() > MAX_COLUMNS || rows.len() < columns.len() {
            continue;
        }
        if let Some(block) = solve(equations, rows, &columns, &outcome.logs, modulus, control)? {
            for (column, value) in block.columns.iter().zip(&block.logarithms) {
                if outcome
                    .logs
                    .insert(column.clone(), crate::sieve::number(value, modulus)?)
                    .is_some()
                {
                    return Err("cycle overwrote a known logarithm".into());
                }
            }
            outcome.unresolved -= columns.len();
            outcome.blocks.push(block);
        }
    }
    control.check()?;
    Ok(())
}

#[cfg(test)]
mod tests;
