//! Select a singleton-free large-prime core from unique normalized equations.
//! This discards equations, never invents combinations or asserts rank. The
//! retained portable rows remain ordinary independently checkable relations.
use super::*;
use std::collections::VecDeque;

#[derive(Debug, Serialize)]
pub(super) struct Stats {
    pub protected_prime_bound: u32,
    pub input_source_rows: usize,
    pub input_equations: usize,
    pub input_columns: usize,
    pub input_large_prime_columns: usize,
    pub discarded_equations: usize,
    pub retained_equations: usize,
    pub retained_source_rows: usize,
    pub retained_columns: usize,
}
// Incidences are immutable; degree counters and live bits make each transition
// linear in the input nonzeros. A column can cross degree one only once.
fn peel(rows: &[Vec<(usize, Coefficient)>], large: &[bool]) -> Vec<bool> {
    let mut incidence = vec![Vec::new(); large.len()];
    for (i, row) in rows.iter().enumerate() {
        for (c, _) in row {
            if large[*c] {
                incidence[*c].push(i);
            }
        }
    }
    let mut degree: Vec<_> = incidence.iter().map(Vec::len).collect();
    let mut queue: VecDeque<_> = (0..large.len())
        .filter(|&c| large[c] && degree[c] == 1)
        .collect();
    let mut live = vec![true; rows.len()];
    while let Some(column) = queue.pop_front() {
        if degree[column] != 1 {
            continue;
        }
        let row = *incidence[column]
            .iter()
            .find(|&&i| live[i])
            .expect("live singleton incidence");
        live[row] = false;
        for (c, _) in &rows[row] {
            if large[*c] {
                degree[*c] -= 1;
                if degree[*c] == 1 {
                    queue.push_back(*c);
                }
            }
        }
    }
    live
}
pub(super) fn select(
    source: sources::Data,
    proof: units::Witness,
    protected_bound: Option<u32>,
) -> Result<(sources::Data, Stats)> {
    let bound = source
        .sources()
        .iter()
        .map(|s| s.manifest.base().bound())
        .max()
        .ok_or("missing relation sources")?;
    let bound = protected_bound.unwrap_or(bound);
    let maximum = source
        .sources()
        .iter()
        .map(|s| s.manifest.base().bound())
        .max()
        .unwrap();
    if !(2..=maximum).contains(&bound) {
        return Err(
            "core bound must be between two and the largest input factor-base bound".into(),
        );
    }

    // Force temporary multi-source provenance even for one source. No temporary
    // context is published; the selected portable source is rebuilt normally.
    let (system, context) = construct_many(source.sources(), proof, true, None)?;
    let large: Vec<_> = context
        .columns
        .iter()
        .map(|c| matches!(c,Column::Ideal{prime,..} if *prime>u64::from(bound)))
        .collect();
    let live = peel(&system.rows, &large);
    let count = live.iter().filter(|&&x| x).count();
    let mut stats = Stats {
        protected_prime_bound: bound,
        input_source_rows: context.source_rows,
        input_equations: system.rows.len(),
        input_columns: system.columns,
        input_large_prime_columns: large.iter().filter(|&&x| x).count(),
        discarded_equations: system.rows.len() - count,
        retained_equations: count,
        retained_source_rows: 0,
        retained_columns: 0,
    };
    if count == 0 {
        return Err("no equations remain after pruning large-prime singletons; collect more connected relations".into());
    }
    if count == live.len() {
        stats.retained_source_rows = context.source_rows;
        stats.retained_columns = system.columns;
        return Ok((source, stats));
    }
    let refs = &context
        .aggregation
        .as_ref()
        .ok_or("missing normalized equation provenance")?
        .equation_sources;
    let mut keep: Vec<Vec<bool>> = source
        .sources()
        .iter()
        .map(|s| vec![false; s.rows.len()])
        .collect();
    for (i, reference) in refs.iter().enumerate() {
        if live[i] {
            keep[reference.source][reference.row] = true;
        }
    }
    let compact = matches!(&source, sources::Data::Shared(_));
    let mut selected = Vec::new();
    for (mut snapshot, keep) in source.into_sources().into_iter().zip(keep) {
        let mut i = 0;
        snapshot.rows.retain(|_| {
            let take = keep[i];
            i += 1;
            take
        });
        if !snapshot.rows.is_empty() {
            selected.push(snapshot);
        }
    }
    let source = sources::Data::from_selected(selected, compact)?;
    stats.retained_source_rows = source.sources().iter().map(|s| s.rows.len()).sum();
    // Column names and equation provenance are recomputed from retained rows by
    // build(). Original manifests and each journal grid index remain unchanged.
    Ok((source, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(cols: &[usize]) -> Vec<(usize, Coefficient)> {
        cols.iter()
            .map(|&c| (c, Coefficient::Residue("1".into())))
            .collect()
    }
    #[test]
    fn cascading_singletons_keep_cycles_protected_columns_and_true_unique_rows() {
        let mut rows = vec![
            row(&[0, 1]),
            row(&[1, 2]),
            row(&[2, 3]),
            row(&[4, 5]),
            row(&[4, 5]),
            row(&[0]),
        ];
        rows[4][1].1 = Coefficient::Residue("2".into());
        assert_eq!(
            peel(&rows, &[false, true, true, true, true, true]),
            [false, false, false, true, true, true]
        );
        assert_eq!(peel(&rows, &[false; 6]), [true; 6]);
        assert_eq!(peel(&[row(&[0])], &[true]), [false]);
        assert_eq!(peel(&[row(&[0])], &[false]), [true]);
    }
    #[test]
    fn linear_queue_matches_repeated_independent_degree_scans() {
        let mut seed = 42u64;
        for n in 1..=19 {
            for m in 1..=31 {
                for _ in 0..3 {
                    let mut next = || {
                        seed = seed
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        seed
                    };
                    let large: Vec<_> = (0..n).map(|_| next() % 3 != 0).collect();
                    let rows: Vec<_> = (0..m)
                        .map(|_| row(&(0..n).filter(|_| next() % 7 == 0).collect::<Vec<_>>()))
                        .collect();
                    let mut expected = vec![true; m];
                    loop {
                        let mut degree = vec![0; n];
                        for (i, row) in rows.iter().enumerate() {
                            if expected[i] {
                                for (c, _) in row {
                                    degree[*c] += 1;
                                }
                            }
                        }
                        let remove: Vec<_> = (0..m)
                            .filter(|&i| {
                                expected[i]
                                    && rows[i].iter().any(|&(c, _)| large[c] && degree[c] == 1)
                            })
                            .collect();
                        if remove.is_empty() {
                            break;
                        }
                        for i in remove {
                            expected[i] = false;
                        }
                    }
                    assert_eq!(peel(&rows, &large), expected);
                }
            }
        }
    }
}
