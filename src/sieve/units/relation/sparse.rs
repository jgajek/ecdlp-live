//! Bounded incremental divisor elimination with a compact reconstruction DAG.
//! Stop at the first dependency with nonzero quadratic unit-map image.
use super::*;
const MAX_FILL: usize = 4096;
const MAX_TERMS: usize = 1_000_000;
type Ideal = (u64, u64);
struct Pivot {
    row: usize,
    divisor: BTreeMap<Ideal, BigUint>,
    lambda: BigUint,
    scale: BigUint,
    trail: Vec<(usize, BigUint)>,
}
fn subtract(a: &BigUint, b: &BigUint, c: &BigUint, order: &BigUint) -> BigUint {
    let term = b * c % order;
    if a >= &term {
        a - term
    } else {
        order + a - term
    }
}
pub(super) fn search(
    source: &Snapshot,
    order: &BigUint,
    control: &linear::Control,
) -> Result<Option<linear::Answer>> {
    let mut names = BTreeMap::new();
    let mut pivots: Vec<Pivot> = Vec::new();
    let mut stored = 0;
    'rows: for (row_index, row) in source.rows.iter().enumerate() {
        control.check()?;
        let mut divisor = BTreeMap::from([((0, 0), order - 1u32)]);
        for power in &row.powers[1] {
            divisor.insert((power.prime, power.root), power.exponent.into());
        }
        let mut lambda = crate::sieve::number(&row.full_maps[1][1], order)?;
        let mut trail = Vec::new();
        while let Some((&key, value)) = divisor.first_key_value() {
            control.check()?;
            let value = value.clone();
            let Some(&index) = names.get(&key) else {
                let scale = value
                    .modinv(order)
                    .ok_or("noninvertible unit-class pivot")?;
                for value in divisor.values_mut() {
                    *value = &*value * &scale % order;
                }
                lambda = lambda * &scale % order;
                stored += divisor.len() + trail.len();
                if stored > MAX_TERMS {
                    return Ok(None);
                }
                names.insert(key, pivots.len());
                pivots.push(Pivot {
                    row: row_index,
                    divisor,
                    lambda,
                    scale,
                    trail,
                });
                continue 'rows;
            };
            let pivot: &Pivot = &pivots[index];
            trail.push((index, value.clone()));
            for (i, (key, c)) in pivot.divisor.iter().enumerate() {
                if i % 256 == 0 {
                    control.check()?;
                }
                let old = divisor.get(key).cloned().unwrap_or_default();
                let new = subtract(&old, &value, c, order);
                if new.is_zero() {
                    divisor.remove(key);
                } else {
                    divisor.insert(*key, new);
                }
            }
            lambda = subtract(&lambda, &value, &pivot.lambda, order);
            if divisor.len() > MAX_FILL || stored + trail.len() > MAX_TERMS {
                return Ok(None);
            }
        }
        if lambda.is_zero() {
            continue;
        }
        let inverse = lambda
            .modinv(order)
            .ok_or("noninvertible unit-class dependency")?;
        let mut vector = vec![BigUint::zero(); source.rows.len()];
        vector[row_index] = inverse.clone();
        let mut pending = vec![BigUint::zero(); pivots.len()];
        for (j, c) in trail {
            pending[j] = subtract(&pending[j], &inverse, &c, order);
        }
        for (j, pivot) in pivots.iter().enumerate().rev() {
            control.check()?;
            let weight = &pending[j] * &pivot.scale % order;
            if weight.is_zero() {
                continue;
            }
            vector[pivot.row] = (&vector[pivot.row] + &weight) % order;
            for (k, c) in &pivot.trail {
                pending[*k] = subtract(&pending[*k], &weight, c, order);
            }
        }
        eprintln!(
            "Sparse unit-class word: {}",
            serde_json::json!({"visited_rows":row_index+1,"pivots":pivots.len(),"stored_terms":stored,"nonzero_terms":vector.iter().filter(|v| !v.is_zero()).count()})
        );
        return Ok(Some(linear::Answer {
            vector,
            attempts: 0,
        }));
    }
    Ok(None)
}
