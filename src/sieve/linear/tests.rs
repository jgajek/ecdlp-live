use super::*;
use crate::general::Group;
use ecdlp_core::curves::ALL_CURVES;
use num_traits::One;
use std::time::Duration;

fn control() -> Control {
    Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
#[test]
fn replay_tasks_obey_the_private_pool_budget_and_join_before_returning() {
    use std::sync::atomic::AtomicUsize;
    for threads in [1, 3] {
        let mut c = control();
        c.set_threads(threads).unwrap();
        let visits: Vec<_> = (0..threads).map(|_| AtomicUsize::new(0)).collect();
        c.run_workers(threads, |index| {
            visits[index].fetch_add(1, Ordering::Relaxed);
            Ok(())
        })
        .unwrap();
        assert!(visits.iter().all(|v| v.load(Ordering::Relaxed) == 1));
        assert!(c.run_workers(0, |_| panic!("invalid count ran")).is_err());
        assert!(c
            .run_workers(threads + 1, |_| panic!("over budget ran"))
            .is_err());
        let stopped = c.stop_flag();
        assert!(c
            .run_workers(threads, |index| {
                visits[index].fetch_add(1, Ordering::Relaxed);
                stopped.store(true, Ordering::Relaxed);
                Ok(())
            })
            .is_err());
        assert!(c
            .run_workers(threads, |_| panic!("stopped task ran"))
            .is_err());
        assert_eq!(c.applications, 0);
    }
    let c = control();
    assert_eq!(
        c.run_workers(1, |_| Err("worker failure".into()))
            .unwrap_err()
            .to_string(),
        "worker failure"
    );
    let expired = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(expired
        .run_workers(1, |_| panic!("expired task ran"))
        .is_err());
}
fn system(columns: usize, rows: Vec<Vec<(usize, i64)>>, rhs: Option<Vec<String>>) -> System {
    System {
        schema: super::super::SYSTEM.into(),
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
#[test]
fn wide_modular_coefficients_solve_rectangular_systems_for_all_subgroup_widths() {
    fn check<const L: usize>(input: &System, p: &BigUint, expected: &[BigUint]) {
        for filtered in [false, true] {
            let result = if filtered {
                run_filtered::<L>(input, p, Mode::Solve, 32, 42, &mut control())
            } else {
                run::<L>(input, p, Mode::Solve, 32, 42, &mut control())
            }
            .unwrap();
            assert_eq!(result.vector, expected);
            input.verify(p, Mode::Solve, &result.vector).unwrap();
            let mut inconsistent = input.clone();
            let rhs = inconsistent.rhs.as_mut().unwrap();
            rhs[2] = ((BigUint::parse_bytes(rhs[2].as_bytes(), 16).unwrap() + 1u32) % p)
                .to_str_radix(16);
            assert!(if filtered {
                run_filtered::<L>(&inconsistent, p, Mode::Solve, 8, 42, &mut control())
            } else {
                run::<L>(&inconsistent, p, Mode::Solve, 8, 42, &mut control())
            }
            .is_err());
        }
    }
    for spec in ALL_CURVES {
        let p = Group::for_curve(spec.id).order();
        if p.bits() > 9 * 64 {
            continue;
        }
        let a = &p - 2u32;
        let b = &p / 2u32 + 123u32;
        let values = [
            [a.clone(), BigUint::one()],
            [BigUint::one(), b.clone()],
            [a + 1u32, b + 1u32],
        ];
        let expected = [&p - 7u32, &p / 3u32 + 1u32];
        let rows = values
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(i, c)| (i, crate::sieve::Coefficient::Residue(c.to_str_radix(16))))
                    .collect()
            })
            .collect();
        let rhs = values
            .iter()
            .map(|row| ((&row[0] * &expected[0] + &row[1] * &expected[1]) % &p).to_str_radix(16))
            .collect();
        let input = System {
            schema: crate::sieve::MODULAR_SYSTEM.into(),
            curve: spec.id.as_str().into(),
            columns: 2,
            rows,
            rhs: Some(rhs),
        };
        input.validate().unwrap();
        match p.bits().div_ceil(64) {
            1 => check::<1>(&input, &p, &expected),
            2 => check::<2>(&input, &p, &expected),
            3 => check::<3>(&input, &p, &expected),
            4 => check::<4>(&input, &p, &expected),
            5 => check::<5>(&input, &p, &expected),
            6 => check::<6>(&input, &p, &expected),
            7 => check::<7>(&input, &p, &expected),
            8 => check::<8>(&input, &p, &expected),
            9 => check::<9>(&input, &p, &expected),
            _ => unreachable!(),
        }
    }
}
#[test]
fn tiny_rectangular_affine_search_never_accepts_a_zero_homogenizing_coordinate() {
    let p = BigUint::from(3u32);
    for columns in [1, 2] {
        let row_count = 3 - columns;
        for matrix in 0..9u32 {
            let coeff = [i64::from(matrix / 3), i64::from(matrix % 3)];
            for right in 0..3u32.pow(row_count as u32) {
                let rows = if columns == 1 {
                    vec![vec![(0, coeff[0])], vec![(0, coeff[1])]]
                } else {
                    vec![vec![(0, coeff[0]), (1, coeff[1])]]
                };
                let rhs: Vec<_> = (0..row_count)
                    .map(|i| ((right / 3u32.pow(i as u32)) % 3).to_string())
                    .collect();
                let input = system(columns, rows, Some(rhs));
                let exists = (0..3u32.pow(columns as u32)).any(|x| {
                    let v: Vec<_> = (0..columns)
                        .map(|i| BigUint::from((x / 3u32.pow(i as u32)) % 3))
                        .collect();
                    input.verify(&p, Mode::Solve, &v).is_ok()
                });
                for filtered in [false, true] {
                    let result = if filtered {
                        run_filtered::<1>(&input, &p, Mode::Solve, 64, 42, &mut control())
                    } else {
                        run::<1>(&input, &p, Mode::Solve, 64, 42, &mut control())
                    };
                    assert_eq!(result.is_ok(), exists);
                    if let Ok(answer) = result {
                        input.verify(&p, Mode::Solve, &answer.vector).unwrap();
                    }
                }
            }
        }
    }
}
fn dense_solution(system: &System, modulus: &BigUint) -> Option<Vec<BigUint>> {
    let n = system.columns;
    let mut a = vec![vec![BigUint::zero(); n + 1]; n];
    for (i, row) in system.rows.iter().enumerate() {
        for (column, value) in row {
            let (column, value) = (*column, value.signed());
            let term = BigUint::from(value.unsigned_abs()) % modulus;
            a[i][column] = if value < 0 {
                (&a[i][column] + modulus - term) % modulus
            } else {
                (&a[i][column] + term) % modulus
            };
        }
        a[i][n] = BigUint::parse_bytes(system.rhs.as_ref().unwrap()[i].as_bytes(), 16).unwrap();
    }
    for column in 0..n {
        let pivot = (column..n).find(|&r| !a[r][column].is_zero())?;
        a.swap(pivot, column);
        let inverse = a[column][column].modinv(modulus)?;
        for value in &mut a[column][column..=n] {
            *value = &*value * &inverse % modulus;
        }
        let pivot_row = a[column].clone();
        for (row, values) in a.iter_mut().enumerate() {
            if row == column {
                continue;
            }
            let scale = values[column].clone();
            for (value, pivot) in values[column..].iter_mut().zip(&pivot_row[column..]) {
                *value = (&*value + modulus - &scale * pivot % modulus) % modulus;
            }
        }
    }
    Some(a.into_iter().map(|row| row[n].clone()).collect())
}

fn check_square<const L: usize>(modulus: &BigUint) {
    let n = 12;
    let mut rows: Vec<_> = (0..n).map(|i| vec![(i, 1)]).collect();
    let mut rng = SplitMix64::new(991);
    // Row additions preserve invertibility; input retains duplicates and signs.
    for _ in 0..18 {
        let target = rng.next_u64() as usize % n;
        let source = (target + 1 + rng.next_u64() as usize % (n - 1)) % n;
        let sign = if rng.next_u64() & 1 == 0 { 1 } else { -1 };
        let extra: Vec<_> = rows[source].iter().map(|&(j, v)| (j, sign * v)).collect();
        rows[target].extend(extra);
    }
    rows[0].extend([(0, i64::MIN), (0, i64::MAX), (0, 1)]);
    let x: Vec<_> = (0..n).map(|i| modulus - BigUint::from(i + 1)).collect();
    let rhs = rows
        .iter()
        .map(|row| {
            let mut sum = BigUint::zero();
            for &(column, coefficient) in row {
                let value = &x[column] * coefficient.unsigned_abs() % modulus;
                sum = if coefficient < 0 {
                    (sum + modulus - value) % modulus
                } else {
                    (sum + value) % modulus
                };
            }
            sum.to_str_radix(16)
        })
        .collect();
    let system = system(n, rows, Some(rhs));
    assert_eq!(dense_solution(&system, modulus).unwrap(), x);
    let answer = run::<L>(&system, modulus, Mode::Solve, 16, 42, &mut control()).unwrap();
    assert_eq!(answer.vector, x);
    let filtered =
        run_filtered::<L>(&system, modulus, Mode::Solve, 16, 42, &mut control()).unwrap();
    assert_eq!(filtered.vector, x);
    system.verify(modulus, Mode::Solve, &answer.vector).unwrap();
    let matrix = Matrix::<L>::new(&system, modulus, &control()).unwrap();
    let input: Vec<_> = (0..n)
        .map(|i| matrix.f.encode(&BigUint::from(i + 1)))
        .collect();
    let mut output = vec![Uint::ZERO; n];
    matrix
        .apply(&input, &mut output, true, &mut control())
        .unwrap();
    let mut expected = vec![BigUint::zero(); n];
    for (i, row) in system.rows.iter().enumerate() {
        for (column, coefficient) in row {
            let (column, coefficient) = (*column, coefficient.signed());
            let term = BigUint::from(i + 1) * coefficient.unsigned_abs() % modulus;
            expected[column] = if coefficient < 0 {
                (&expected[column] + modulus - term) % modulus
            } else {
                (&expected[column] + term) % modulus
            };
        }
    }
    assert_eq!(
        output
            .iter()
            .map(|&x| matrix.f.decode(x))
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn sparse_solves_and_transposes_match_independent_elimination_for_every_subgroup() {
    for curve in ALL_CURVES {
        let modulus = crate::general::Group::for_curve(curve.id).order();
        if modulus.bits() > 9 * u64::from(crypto_bigint::Word::BITS) {
            continue;
        }
        match modulus
            .bits()
            .div_ceil(u64::from(crypto_bigint::Word::BITS))
        {
            1 => check_square::<1>(&modulus),
            2 => check_square::<2>(&modulus),
            3 => check_square::<3>(&modulus),
            4 => check_square::<4>(&modulus),
            5 => check_square::<5>(&modulus),
            6 => check_square::<6>(&modulus),
            7 => check_square::<7>(&modulus),
            8 => check_square::<8>(&modulus),
            9 => check_square::<9>(&modulus),
            _ => panic!("unexpected subgroup width"),
        }
    }
}

#[test]
fn kernel_handles_nilpotence_repeated_roots_rectangles_and_zero_matrices() {
    let modulus = BigUint::from(101u32);
    let cases = [
        system(3, vec![vec![(1, 1)], vec![(2, 1)], vec![]], None),
        system(4, vec![vec![(0, 2)], vec![(1, 2)], vec![], vec![]], None),
        system(3, vec![vec![], vec![], vec![]], None),
        system(4, vec![vec![(0, 1), (1, -1)], vec![(2, 1), (3, -1)]], None),
        system(
            3,
            vec![
                vec![(0, 1), (1, 1)],
                vec![(0, -1), (1, -1)],
                vec![(0, 2), (1, 2)],
                vec![],
            ],
            None,
        ),
        system(1, vec![vec![]], None),
    ];
    for system in cases {
        for seed in 0..8 {
            let answer =
                run::<1>(&system, &modulus, Mode::Kernel, 32, seed, &mut control()).unwrap();
            system
                .verify(&modulus, Mode::Kernel, &answer.vector)
                .unwrap();
        }
    }
    // An isotropic row over F5 makes the Gram matrix nilpotent. Real-field
    // positive-definiteness arguments are invalid over finite fields.
    let system = system(2, vec![vec![(0, 1), (1, 2)]], None);
    for seed in 0..8 {
        let p = BigUint::from(5u32);
        let answer = run::<1>(&system, &p, Mode::Kernel, 32, seed, &mut control()).unwrap();
        system.verify(&p, Mode::Kernel, &answer.vector).unwrap();
    }
}

#[test]
fn impossible_results_cancellation_and_deadline_never_return_a_certificate() {
    let p = BigUint::from(101u32);
    let nonsingular = system(2, vec![vec![(0, 1)], vec![(1, 1)]], None);
    assert!(run::<1>(&nonsingular, &p, Mode::Kernel, 8, 42, &mut control()).is_err());
    let inconsistent = system(2, vec![vec![], vec![]], Some(vec!["1".into(), "0".into()]));
    assert!(run::<1>(&inconsistent, &p, Mode::Solve, 8, 42, &mut control()).is_err());
    let zero_rhs = system(2, vec![vec![], vec![]], Some(vec!["0".into(), "0".into()]));
    let answer = run::<1>(&zero_rhs, &p, Mode::Solve, 8, 42, &mut control()).unwrap();
    assert_eq!(answer.vector, vec![BigUint::zero(); 2]);
    let mut stopped = control();
    stopped.stop.store(true, Ordering::Relaxed);
    assert!(run::<1>(&zero_rhs, &p, Mode::Solve, 8, 42, &mut stopped).is_err());
    let mut expired = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(run::<1>(&zero_rhs, &p, Mode::Solve, 8, 42, &mut expired).is_err());
    assert!(nonsingular
        .verify(&p, Mode::Kernel, &[BigUint::zero(), BigUint::zero()])
        .is_err());
}

#[test]
fn recurrence_recovers_transient_and_repeated_factor_sequences() {
    let f = Field::<1>::new(&BigUint::from(101u32));
    let s: Vec<_> = (0..12)
        .map(|i| f.encode(&BigUint::from(i as u32)))
        .collect();
    let polynomial = minimal(&f, &s, &control()).unwrap();
    assert_eq!(
        polynomial.iter().map(|&x| f.decode(x)).collect::<Vec<_>>(),
        vec![BigUint::one(), BigUint::from(99u32), BigUint::one()]
    );
    let mut transient = vec![Uint::ZERO; 8];
    transient[1] = f.one;
    let polynomial = minimal(&f, &transient, &control()).unwrap();
    assert_eq!(
        polynomial.iter().map(|&x| f.decode(x)).collect::<Vec<_>>(),
        vec![BigUint::zero(), BigUint::zero(), BigUint::one()]
    );
}

#[test]
fn every_two_by_two_matrix_over_f3_has_checked_solutions_or_a_nonzero_kernel() {
    let p = BigUint::from(3u32);
    for code in 0..81 {
        let mut digits = code;
        let rows: Vec<Vec<_>> = (0..2)
            .map(|_| {
                (0..2)
                    .map(|j| {
                        let value = digits % 3;
                        digits /= 3;
                        (j, value)
                    })
                    .collect()
            })
            .collect();
        let mut input = system(2, rows, Some(vec!["1".into(), "1".into()]));
        if dense_solution(&input, &p).is_some() {
            for rhs in 0..9 {
                input.rhs = Some(vec![format!("{:x}", rhs % 3), format!("{:x}", rhs / 3)]);
                let expected = dense_solution(&input, &p).unwrap();
                let answer = run::<1>(&input, &p, Mode::Solve, 64, 42, &mut control()).unwrap();
                assert_eq!(answer.vector, expected);
                let filtered =
                    run_filtered::<1>(&input, &p, Mode::Solve, 64, 42, &mut control()).unwrap();
                assert_eq!(filtered.vector, expected);
            }
        } else {
            input.rhs = None;
            let answer = run::<1>(&input, &p, Mode::Kernel, 64, 42, &mut control()).unwrap();
            input.verify(&p, Mode::Kernel, &answer.vector).unwrap();
            let filtered =
                run_filtered::<1>(&input, &p, Mode::Kernel, 64, 42, &mut control()).unwrap();
            input.verify(&p, Mode::Kernel, &filtered.vector).unwrap();
        }
    }
}
