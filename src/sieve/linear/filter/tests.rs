use super::*;
use std::time::Duration;

fn control() -> Control {
    Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
fn system(columns: usize, rows: Vec<Vec<(usize, i64)>>, rhs: Option<Vec<String>>) -> System {
    System {
        schema: crate::sieve::SYSTEM.into(),
        curve: "ss-128".into(),
        columns,
        rows: rows
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|(i, c)| (i, crate::sieve::Coefficient::Signed(c)))
                    .collect()
            })
            .collect(),
        rhs,
    }
}
// Independent BigUint RREF, used to check rank AND a basis for the core kernel.
fn rref(
    mut rows: Vec<Vec<BigUint>>,
    columns: usize,
    p: &BigUint,
) -> (Vec<Vec<BigUint>>, Vec<usize>) {
    let mut pivots = Vec::new();
    for column in 0..columns {
        let Some(r) = (pivots.len()..rows.len()).find(|&r| !rows[r][column].is_zero()) else {
            continue;
        };
        rows.swap(r, pivots.len());
        let r = pivots.len();
        let inverse = rows[r][column].modinv(p).unwrap();
        for x in &mut rows[r] {
            *x = &*x * &inverse % p;
        }
        let pivot = rows[r].clone();
        for (i, row) in rows.iter_mut().enumerate() {
            if i == r {
                continue;
            }
            let factor = row[column].clone();
            for (x, y) in row.iter_mut().zip(&pivot) {
                *x = (&*x + p - &factor * y % p) % p;
            }
        }
        pivots.push(column);
    }
    (rows, pivots)
}
fn dense(input: &System, p: &BigUint) -> Vec<Vec<BigUint>> {
    input
        .rows
        .iter()
        .map(|row| {
            let mut out = vec![BigUint::zero(); input.columns];
            for (c, a) in row {
                let (c, a) = (*c, a.signed());
                let value = BigUint::from(a.unsigned_abs()) % p;
                out[c] = if a < 0 {
                    (&out[c] + p - value) % p
                } else {
                    (&out[c] + value) % p
                };
            }
            out
        })
        .collect()
}
fn inspect(input: &System, p: &BigUint, trace_limit: usize, row_limit: usize) {
    let matrix = Matrix::<1>::new(input, p, &control()).unwrap();
    let f = matrix.f;
    let reduced = reduce_with_limits(&matrix, None, &control(), trace_limit, row_limit, 3).unwrap();
    let (_, original_pivots) = rref(dense(input, p), input.columns, p);
    let mut core = vec![vec![BigUint::zero(); reduced.matrix.columns]; reduced.matrix.rows()];
    for (r, row) in core.iter_mut().enumerate() {
        for i in reduced.matrix.offsets[r]..reduced.matrix.offsets[r + 1] {
            row[reduced.matrix.indices[i]] = f.decode(reduced.matrix.values[i]);
        }
    }
    let (core, pivots) = rref(core, reduced.matrix.columns, p);
    assert_eq!(original_pivots.len(), reduced.pivots.len() + pivots.len());
    assert_eq!(
        input.columns - original_pivots.len(),
        reduced.free.len() + reduced.matrix.columns - pivots.len()
    );
    assert!(reduced.matrix.values.len() <= matrix.values.len().saturating_mul(2));
    assert!(reduced.stats.peak_nonzeros <= matrix.values.len().saturating_mul(2));
    assert!(reduced.stats.trace_coefficients <= trace_limit);
    for &free in &reduced.free {
        let vector = reduced
            .lift(
                &vec![Uint::ZERO; reduced.matrix.columns],
                Some(free),
                &control(),
            )
            .unwrap();
        input
            .verify(
                p,
                Mode::Kernel,
                &vector.iter().map(|&x| f.decode(x)).collect::<Vec<_>>(),
            )
            .unwrap();
    }
    for free in 0..reduced.matrix.columns {
        if pivots.contains(&free) {
            continue;
        }
        let mut basis = vec![Uint::ZERO; reduced.matrix.columns];
        basis[free] = f.one;
        for (r, &column) in pivots.iter().enumerate() {
            basis[column] = f.encode(&((p - &core[r][free]) % p));
        }
        let vector = reduced.lift(&basis, None, &control()).unwrap();
        input
            .verify(
                p,
                Mode::Kernel,
                &vector.iter().map(|&x| f.decode(x)).collect::<Vec<_>>(),
            )
            .unwrap();
    }
}

#[test]
fn filtered_rank_and_every_reconstructed_kernel_basis_match_independent_elimination() {
    let mut rng = SplitMix64::new(9983);
    for prime in [3u32, 5, 101] {
        let p = BigUint::from(prime);
        for _ in 0..300 {
            let m = 1 + rng.next_u64() as usize % 8;
            let n = 1 + rng.next_u64() as usize % 8;
            let rows = (0..m)
                .map(|_| {
                    (0..n)
                        .filter_map(|c| {
                            let a = (rng.next_u64() % 7) as i64 - 3;
                            (a != 0 && rng.next_u64() & 1 == 0).then_some((c, a))
                        })
                        .collect()
                })
                .collect();
            let input = system(n, rows, None);
            inspect(&input, &p, MAX_TRACE, MAX_MERGED_ROW);
            // Tiny limits exercise valid partial filtering, not just full merges.
            inspect(&input, &p, 2, 2);
        }
    }
}

#[test]
fn degree_three_merges_reconstruct_an_exact_affine_solution() {
    let p = BigUint::from(101u32);
    // Every column initially occurs in three equations, so degree-one/two
    // filtering alone leaves the whole system untouched.
    let rows = vec![
        vec![(1, 1), (2, 1), (3, 1)],
        vec![(0, 1), (2, 1), (3, 1)],
        vec![(0, 1), (1, 1), (3, 1)],
        vec![(0, 1), (1, 1), (2, 1)],
    ];
    let expected: Vec<_> = [2u32, 3, 5, 7].map(BigUint::from).into();
    let mut input = system(4, rows, None);
    let rhs: Vec<_> = dense(&input, &p)
        .iter()
        .map(|row| {
            row.iter()
                .zip(&expected)
                .fold(BigUint::zero(), |sum, (a, b)| (sum + a * b) % &p)
        })
        .collect();
    input.rhs = Some(rhs.iter().map(|x| x.to_str_radix(16)).collect());
    let matrix = Matrix::<1>::new(&input, &p, &control()).unwrap();
    let encoded: Vec<_> = rhs.iter().map(|x| matrix.f.encode(x)).collect();
    let reduced = reduce(&matrix, Some(&encoded), &control()).unwrap();
    assert!(reduced.stats.degree_three > 0);
    assert!(reduced.stats.peak_nonzeros <= 2 * matrix.indices.len());
    let core: Vec<_> = reduced
        .columns
        .iter()
        .map(|&c| matrix.f.encode(&expected[c]))
        .collect();
    let lifted = reduced.lift(&core, None, &control()).unwrap();
    assert_eq!(
        lifted
            .iter()
            .map(|&x| matrix.f.decode(x))
            .collect::<Vec<_>>(),
        expected
    );
    input.verify(&p, Mode::Solve, &expected).unwrap();
    inspect(&input, &p, MAX_TRACE, MAX_MERGED_ROW);
    let limited = reduce_with_limits(&matrix, Some(&encoded), &control(), MAX_TRACE, 2, 3).unwrap();
    assert_eq!(limited.stats.degree_three, 0);
    assert_eq!(limited.matrix.columns, 4);
}

#[test]
fn affine_back_substitution_reconstructs_a_dense_core_and_all_eliminated_columns() {
    let p = BigUint::from(101u32);
    let rows = vec![
        vec![(0, 2), (1, 1), (2, 1)],
        vec![(0, 1), (1, 2), (2, 1)],
        vec![(0, 1), (1, 1), (2, 2)],
        vec![(0, 1), (3, 3)],
        vec![(3, -2), (4, 5)],
        vec![(5, 7)],
    ];
    let expected: Vec<_> = (0..6).map(|i| BigUint::from(i as u32 + 2)).collect();
    let mut input = system(6, rows, None);
    let rhs: Vec<_> = dense(&input, &p)
        .iter()
        .map(|row| {
            row.iter()
                .zip(&expected)
                .fold(BigUint::zero(), |sum, (a, b)| (sum + a * b) % &p)
        })
        .collect();
    input.rhs = Some(rhs.iter().map(|x| x.to_str_radix(16)).collect());
    let matrix = Matrix::<1>::new(&input, &p, &control()).unwrap();
    let encoded: Vec<_> = rhs.iter().map(|x| matrix.f.encode(x)).collect();
    let reduced = reduce(&matrix, Some(&encoded), &control()).unwrap();
    assert!(reduced.matrix.columns <= 3);
    assert!(reduced.matrix.rows() <= 3);
    let core: Vec<_> = reduced
        .columns
        .iter()
        .map(|&c| matrix.f.encode(&expected[c]))
        .collect();
    let lifted = reduced.lift(&core, None, &control()).unwrap();
    assert_eq!(
        lifted
            .iter()
            .map(|&x| matrix.f.decode(x))
            .collect::<Vec<_>>(),
        expected
    );
    let answer = run_filtered::<1>(&input, &p, Mode::Solve, 32, 42, &mut control()).unwrap();
    assert_eq!(answer.vector, expected);
    input.verify(&p, Mode::Solve, &answer.vector).unwrap();
}

#[test]
fn limits_inconsistency_and_cancellation_do_not_drop_constraints() {
    let p = BigUint::from(101u32);
    let input = system(
        3,
        vec![
            vec![(0, 1), (1, 1)],
            vec![(1, 1), (2, 1)],
            vec![(2, 1), (0, 1)],
        ],
        None,
    );
    let matrix = Matrix::<1>::new(&input, &p, &control()).unwrap();
    let reduced = reduce_with_limits(&matrix, None, &control(), 0, 0, 3).unwrap();
    assert_eq!(reduced.matrix.columns, 3);
    assert!(reduced.stats.trace_limit_reached);
    let inconsistent = system(
        2,
        vec![vec![(0, 1), (1, 1)], vec![(0, 2), (1, 2)]],
        Some(vec!["1".into(), "3".into()]),
    );
    assert!(
        run_filtered::<1>(&inconsistent, &p, Mode::Solve, 8, 42, &mut control())
            .err()
            .unwrap()
            .to_string()
            .contains("inconsistent zero row")
    );
    let stopped = control();
    stopped.stop.store(true, Ordering::Relaxed);
    assert!(reduce(&matrix, None, &stopped).is_err());
    assert!(reduced
        .lift(&[matrix.f.one; 3], Some(0), &control())
        .is_err());
    assert!(reduced.lift(&[matrix.f.one; 2], None, &control()).is_err());
    assert!(reduced.lift(&[matrix.f.one; 3], None, &stopped).is_err());
}
