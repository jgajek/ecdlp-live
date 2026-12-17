use super::*;
use crate::sieve::{Coefficient, MODULAR_SYSTEM};
use ecdlp_core::curves::ALL_CURVES;
use std::time::Duration;

fn control() -> Control {
    Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
fn check<const L: usize>(system: &System, modulus: &BigUint, expected: &[BigUint]) {
    let matrix = Matrix::<L>::new(system, modulus, &control()).unwrap();
    let rhs: Vec<_> = system
        .rhs
        .as_ref()
        .unwrap()
        .iter()
        .map(|v| {
            matrix
                .f
                .encode(&BigUint::parse_bytes(v.as_bytes(), 16).unwrap())
        })
        .collect();
    let answer = solve(&matrix, &rhs, modulus, 42, &mut control())
        .unwrap()
        .expect("full-rank published-field example should not break down");
    assert_eq!(answer.vector, expected);
    assert_eq!(answer.attempts, 1);
    system.verify(modulus, Mode::Solve, &answer.vector).unwrap();
}
#[test]
fn full_width_tall_systems_recover_known_answers_at_every_published_subgroup_width() {
    for spec in ALL_CURVES {
        let modulus = crate::general::Group::for_curve(spec.id).order();
        if modulus.bits() > 9 * 64 {
            continue;
        }
        let n = 7;
        let expected: Vec<_> = (0..n).map(|j| &modulus - (j + 2)).collect();
        // The initial triangular block has a nonzero diagonal, proving unique
        // solvability independently of any randomized search or rank estimate.
        let coefficients: Vec<Vec<BigUint>> = (0..n + 4)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        if i < n && j > i {
                            BigUint::zero()
                        } else {
                            &modulus - BigUint::from(i + j + 1)
                        }
                    })
                    .collect()
            })
            .collect();
        let system = System {
            schema: MODULAR_SYSTEM.into(),
            curve: spec.id.as_str().into(),
            columns: n,
            rows: coefficients
                .iter()
                .map(|row| {
                    row.iter()
                        .enumerate()
                        .map(|(i, c)| (i, Coefficient::Residue(c.to_str_radix(16))))
                        .collect()
                })
                .collect(),
            rhs: Some(
                coefficients
                    .iter()
                    .map(|row| {
                        (row.iter()
                            .zip(&expected)
                            .fold(BigUint::zero(), |sum, (a, b)| sum + a * b)
                            % &modulus)
                            .to_str_radix(16)
                    })
                    .collect(),
            ),
        };
        match modulus.bits().div_ceil(64) {
            1 => check::<1>(&system, &modulus, &expected),
            2 => check::<2>(&system, &modulus, &expected),
            3 => check::<3>(&system, &modulus, &expected),
            4 => check::<4>(&system, &modulus, &expected),
            5 => check::<5>(&system, &modulus, &expected),
            6 => check::<6>(&system, &modulus, &expected),
            7 => check::<7>(&system, &modulus, &expected),
            8 => check::<8>(&system, &modulus, &expected),
            9 => check::<9>(&system, &modulus, &expected),
            _ => unreachable!(),
        }
    }
}
fn wide<const L: usize>(system: &System, modulus: &BigUint) {
    let matrix = Matrix::<L>::new(system, modulus, &control()).unwrap();
    let rhs: Vec<_> = system
        .rhs
        .as_ref()
        .unwrap()
        .iter()
        .map(|v| {
            matrix
                .f
                .encode(&BigUint::parse_bytes(v.as_bytes(), 16).unwrap())
        })
        .collect();
    let mut work = control();
    let answer = solve(&matrix, &rhs, modulus, 42, &mut work)
        .unwrap()
        .unwrap();
    system.verify(modulus, Mode::Solve, &answer.vector).unwrap();
    assert_eq!(answer.vector.len(), system.columns);
    assert!(work.applications <= 2 * matrix.rows() as u64 + 2);
}
#[test]
fn wide_full_row_rank_systems_use_row_dimension_at_all_subgroup_widths() {
    for spec in ALL_CURVES {
        let modulus = crate::general::Group::for_curve(spec.id).order();
        if modulus.bits() > 9 * 64 {
            continue;
        }
        let rows: Vec<_> = (0..4)
            .map(|i| {
                (0..31)
                    .filter_map(|j| {
                        let value = if j < 4 {
                            if j == i {
                                BigUint::from(i + 1u32)
                            } else {
                                BigUint::zero()
                            }
                        } else {
                            &modulus - (i + j + 1)
                        };
                        (!value.is_zero())
                            .then_some((j as usize, Coefficient::Residue(value.to_str_radix(16))))
                    })
                    .collect()
            })
            .collect();
        let system = System {
            schema: MODULAR_SYSTEM.into(),
            curve: spec.id.as_str().into(),
            columns: 31,
            rows,
            rhs: Some(
                (0..4u32)
                    .map(|i| (&modulus - (i + 1)).to_str_radix(16))
                    .collect(),
            ),
        };
        match modulus.bits().div_ceil(64) {
            1 => wide::<1>(&system, &modulus),
            2 => wide::<2>(&system, &modulus),
            3 => wide::<3>(&system, &modulus),
            4 => wide::<4>(&system, &modulus),
            5 => wide::<5>(&system, &modulus),
            6 => wide::<6>(&system, &modulus),
            7 => wide::<7>(&system, &modulus),
            8 => wide::<8>(&system, &modulus),
            9 => wide::<9>(&system, &modulus),
            _ => unreachable!(),
        }
    }
}
fn small(columns: usize, values: &[Vec<i64>], right: &[u32]) -> System {
    System {
        schema: crate::sieve::SYSTEM.into(),
        curve: "ss-36".into(),
        columns,
        rows: values
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(i, &v)| (i, Coefficient::Signed(v)))
                    .collect()
            })
            .collect(),
        rhs: Some(right.iter().map(|v| format!("{v:x}")).collect()),
    }
}
#[test]
fn exhaustive_tiny_fields_check_original_residuals_including_breakdowns() {
    let modulus = BigUint::from(3u32);
    let (mut accepted, mut breakdowns) = (0, 0);
    for (m, n) in [(1usize, 2usize), (2, 1), (2, 2), (3, 2), (2, 3)] {
        for code in 0..3u32.pow((m * n) as u32) {
            let mut digits = code;
            let values: Vec<Vec<_>> = (0..m)
                .map(|_| {
                    (0..n)
                        .map(|_| {
                            let c = i64::from(digits % 3);
                            digits /= 3;
                            c
                        })
                        .collect()
                })
                .collect();
            for right in 0..3u32.pow(m as u32) {
                let rhs: Vec<_> = (0..m).map(|i| right / 3u32.pow(i as u32) % 3).collect();
                let system = small(n, &values, &rhs);
                let matrix = Matrix::<1>::new(&system, &modulus, &control()).unwrap();
                let rhs: Vec<_> = rhs
                    .iter()
                    .map(|v| matrix.f.encode(&BigUint::from(*v)))
                    .collect();
                match solve(&matrix, &rhs, &modulus, 42, &mut control()).unwrap() {
                    Some(answer) => {
                        system
                            .verify(&modulus, Mode::Solve, &answer.vector)
                            .unwrap();
                        accepted += 1;
                    }
                    None => {
                        assert_ne!(right, 0, "zero RHS is always solved exactly");
                        breakdowns += 1;
                    }
                }
            }
        }
    }
    assert!(accepted > 0 && breakdowns > 0);
}
#[test]
fn a_normal_equation_solution_never_certifies_an_inconsistent_original_system() {
    let modulus = BigUint::from(5u32);
    for values in [vec![vec![1], vec![1]], vec![vec![0], vec![0]]] {
        let system = small(1, &values, &[1, 2]);
        let matrix = Matrix::<1>::new(&system, &modulus, &control()).unwrap();
        let rhs = [matrix.f.one, matrix.f.encode(&2u32.into())];
        for seed in 0..32 {
            assert!(solve(&matrix, &rhs, &modulus, seed, &mut control())
                .unwrap()
                .is_none());
        }
    }
}
#[test]
fn a_finite_field_breakdown_falls_back_within_the_total_attempt_budget() {
    let modulus = BigUint::from(3u32);
    let system = small(2, &[vec![1, 0], vec![0, 1]], &[1, 1]);
    let matrix = Matrix::<1>::new(&system, &modulus, &control()).unwrap();
    let rhs = [matrix.f.one, matrix.f.one];
    let seed = (0..100)
        .find(|&seed| {
            solve(&matrix, &rhs, &modulus, seed, &mut control())
                .unwrap()
                .is_none()
        })
        .unwrap();
    let answer = run::<1>(&system, &modulus, Mode::Solve, 64, seed, &mut control()).unwrap();
    assert!((2..=64).contains(&answer.attempts));
    system
        .verify(&modulus, Mode::Solve, &answer.vector)
        .unwrap();
    let mut cancelled = control();
    cancelled.stop.store(true, Ordering::Relaxed);
    assert!(solve(&matrix, &rhs, &modulus, seed, &mut cancelled).is_err());
    let mut expired = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(solve(&matrix, &rhs, &modulus, seed, &mut expired).is_err());
}
