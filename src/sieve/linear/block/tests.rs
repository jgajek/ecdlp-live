use super::*;
use crate::sieve::{Coefficient, MODULAR_SYSTEM, SYSTEM};
use ecdlp_core::curves::ALL_CURVES;
use std::time::Duration;

fn control(width: usize) -> Control {
    let mut c = Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    );
    c.set_block_size(width).unwrap();
    c
}

#[test]
fn borrowed_vector_projections_and_parallel_block_updates_match_integer_equations() {
    let p = crate::general::Group::for_curve(ecdlp_core::curves::CurveId::Ss128).order();
    let f = Field::<2>::new(&p);
    let rows = 4099;
    let width = 3;
    let inner = 7;
    let original: Vec<_> = (0..rows * width).map(|i| &p - (i % 19 + 1)).collect();
    let basis_values: Vec<_> = (0..rows * inner).map(|i| &p - (i % 31 + 1)).collect();
    let coefficients: Vec<_> = (0..inner * width)
        .map(|i| BigUint::from(i * 3 + 1))
        .collect();
    let right: Vec<_> = (0..rows).map(|i| BigUint::from(i * 13 + 7)).collect();
    let basis = Block {
        rows,
        width: inner,
        data: basis_values.iter().map(|v| f.encode(v)).collect(),
    };
    let encoded_coefficients: Vec<_> = coefficients.iter().map(|v| f.encode(v)).collect();
    let encoded_right: Vec<_> = right.iter().map(|v| f.encode(v)).collect();
    for threads in [1, 3] {
        let mut work = control(4);
        work.set_threads(threads).unwrap();
        let mut out = Block {
            rows,
            width,
            data: original.iter().map(|v| f.encode(v)).collect(),
        };
        subtract_product(&mut out, &basis, &encoded_coefficients, &f, &work).unwrap();
        for row in 0..rows {
            for j in 0..width {
                let value = (0..inner).fold(original[row * width + j].clone(), |sum, i| {
                    (&p + sum
                        - (&basis_values[row * inner + i] * &coefficients[i * width + j] % &p))
                        % &p
                });
                assert_eq!(f.decode(out.data[row * width + j]), value);
            }
        }
        let projection = gram_inner(
            basis.view(),
            View {
                rows,
                width: 1,
                data: &encoded_right,
            },
            &f,
            &work,
            false,
        )
        .unwrap();
        for (i, &actual) in projection.iter().enumerate() {
            let expected = (0..rows).fold(BigUint::zero(), |sum, row| {
                (sum + &basis_values[row * inner + i] * &right[row]) % &p
            });
            assert_eq!(f.decode(actual), expected);
        }
        let saved = out.data.clone();
        assert!(subtract_product(
            &mut out,
            &basis,
            &encoded_coefficients[..encoded_coefficients.len() - 1],
            &f,
            &work
        )
        .is_err());
        assert_eq!(out.data, saved);
        assert!(gram_inner(
            basis.view(),
            View {
                rows,
                width: 1,
                data: &encoded_right[..rows - 1]
            },
            &f,
            &work,
            false
        )
        .is_err());
        assert_eq!(work.applications, 0);
    }
}

fn parallel_blocks<const L: usize>(p: BigUint) {
    let system = System {
        schema: SYSTEM.into(),
        curve: "ss-128".into(),
        columns: 97,
        rows: (0..128)
            .map(|r| {
                (0..64)
                    .map(|i| {
                        (
                            (r * 7 + i) % 97,
                            Coefficient::Signed(match i % 4 {
                                0 => 1,
                                1 => -1,
                                _ => i as i64 - 7,
                            }),
                        )
                    })
                    .collect()
            })
            .collect(),
        rhs: None,
    };
    let matrix = Matrix::<L>::new(&system, &p, &control(1)).unwrap();
    let mut serial = control(1);
    let mut parallel = control(1);
    parallel.set_threads(3).unwrap();
    for width in [1, 2, 4, 16] {
        for transpose in [false, true] {
            let source = if transpose {
                matrix.rows()
            } else {
                matrix.columns
            };
            let mut input = Block::zero(source, width);
            for (i, value) in input.data.iter_mut().enumerate() {
                *value = matrix.f.encode(&((&p - 1u32 + BigUint::from(i * 17)) % &p));
            }
            let mut a = Block::zero(0, 1);
            let mut b = a.clone();
            matrix
                .apply_block(&input, &mut a, transpose, &mut serial)
                .unwrap();
            matrix
                .apply_block(&input, &mut b, transpose, &mut parallel)
                .unwrap();
            assert_eq!(a.rows, b.rows);
            assert_eq!(a.width, b.width);
            assert_eq!(a.data, b.data);
            let mut other = Block::zero(a.rows, if width == 16 { 4 } else { width });
            for (i, value) in other.data.iter_mut().enumerate() {
                *value = matrix.f.encode(&BigUint::from(i * 31 + 7));
            }
            assert_eq!(
                gram(&a, &other, &matrix.f, &serial).unwrap(),
                gram(&a, &other, &matrix.f, &parallel).unwrap()
            );
            assert_eq!(
                gram(&a, &a, &matrix.f, &serial).unwrap(),
                gram(&a, &a, &matrix.f, &parallel).unwrap()
            );
            assert_eq!(
                symmetric_gram(&a, &a, &matrix.f, &serial).unwrap(),
                symmetric_gram(&a, &a, &matrix.f, &parallel).unwrap()
            );
        }
    }
    assert_eq!(serial.applications, 46);
    assert_eq!(parallel.applications, 46);
    assert!(matrix.transpose.get().is_some());
}
#[test]
fn parallel_blocks_preserve_every_lane_and_vector_equivalent_count() {
    parallel_blocks::<1>(
        crate::general::Group::for_curve(ecdlp_core::curves::CurveId::Ecdlp52).order(),
    );
    parallel_blocks::<9>(
        crate::general::Group::for_curve(ecdlp_core::curves::CurveId::P521).order(),
    );
}
fn small(columns: usize, rows: &[Vec<i64>], rhs: &[u32]) -> System {
    System {
        schema: SYSTEM.into(),
        curve: "ss-36".into(),
        columns,
        rows: rows
            .iter()
            .map(|r| {
                r.iter()
                    .enumerate()
                    .map(|(i, &v)| (i, Coefficient::Signed(v)))
                    .collect()
            })
            .collect(),
        rhs: Some(rhs.iter().map(|v| format!("{v:x}")).collect()),
    }
}
fn encode<const L: usize>(matrix: &Matrix<L>, system: &System) -> Vec<Uint<L>> {
    system
        .rhs
        .as_ref()
        .unwrap()
        .iter()
        .map(|s| {
            matrix
                .f
                .encode(&BigUint::parse_bytes(s.as_bytes(), 16).unwrap())
        })
        .collect()
}
fn products<const L: usize>() {
    let p = BigUint::from(65537u32);
    let s = small(
        5,
        &[
            vec![1, -1, 0, 3, -5],
            vec![9, 1, 1, -1, 2],
            vec![0, 0, 0, 0, 0],
            vec![-1, 4, 17, 1, 1],
            vec![3, -4, -5, 6, -7],
            vec![0, 1, -1, 0, 11],
        ],
        &[1; 6],
    );
    let matrix = Matrix::<L>::new(&s, &p, &control(1)).unwrap();
    for width in [1, 2, 3, 4, 7, 16] {
        for transpose in [false, true] {
            let rows = if transpose {
                matrix.rows()
            } else {
                matrix.columns
            };
            let mut input = Block::zero(rows, width);
            for (i, v) in input.data.iter_mut().enumerate() {
                *v = matrix.f.encode(&(&p - (i as u32 + 1)));
            }
            let mut out = Block::zero(0, 0);
            let mut work = control(width);
            matrix
                .apply_block(&input, &mut out, transpose, &mut work)
                .unwrap();
            assert_eq!(work.applications, width as u64);
            for lane in 0..width {
                let vector = (0..rows)
                    .map(|r| input.data[r * width + lane])
                    .collect::<Vec<_>>();
                let mut expected = vec![Uint::ZERO; out.rows];
                matrix
                    .apply(&vector, &mut expected, transpose, &mut control(1))
                    .unwrap();
                assert_eq!(
                    expected,
                    (0..out.rows)
                        .map(|r| out.data[r * width + lane])
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}
#[test]
fn blocked_sparse_passes_match_scalar_products_in_both_directions_at_every_limb_width() {
    products::<1>();
    products::<2>();
    products::<3>();
    products::<4>();
    products::<6>();
}
#[test]
fn exhaustive_small_rectangular_systems_never_accept_a_false_original_residual() {
    let p = BigUint::from(3u32);
    let (mut accepted, mut breakdowns) = (0, 0);
    for (m, n) in [(1usize, 2usize), (2, 1), (2, 2), (3, 2), (2, 3)] {
        for code in 0..3u32.pow((m * n) as u32) {
            let mut digits = code;
            let rows = (0..m)
                .map(|_| {
                    (0..n)
                        .map(|_| {
                            let x = i64::from(digits % 3);
                            digits /= 3;
                            x
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            for right in 0..3u32.pow(m as u32) {
                let values = (0..m)
                    .map(|i| right / 3u32.pow(i as u32) % 3)
                    .collect::<Vec<_>>();
                let system = small(n, &rows, &values);
                let matrix = Matrix::<1>::new(&system, &p, &control(2)).unwrap();
                let rhs = encode(&matrix, &system);
                let outcome = solve(&matrix, &rhs, &p, 42, &mut control(2)).unwrap();
                if let Some(answer) = outcome.answer {
                    system.verify(&p, Mode::Solve, &answer.vector).unwrap();
                    accepted += 1;
                    assert!(outcome.stats.verified);
                } else {
                    assert_ne!(right, 0);
                    breakdowns += 1;
                }
            }
        }
    }
    assert!(accepted > 0 && breakdowns > 0);
}
fn published<const L: usize>(p: &BigUint, n: usize, width: usize, wide: bool) -> usize {
    let (m, columns) = if wide { (n, n + 11) } else { (n + 4, n) };
    let expected = (0..columns).map(|i| p - (i as u32 + 2)).collect::<Vec<_>>();
    let values = (0..m)
        .map(|i| {
            (0..columns)
                .map(|j| {
                    if i < n && j < n && j > i {
                        BigUint::zero()
                    } else {
                        p - (i as u32 + j as u32 + 1)
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let s = System {
        schema: MODULAR_SYSTEM.into(),
        curve: "ss-36".into(),
        columns,
        rows: values
            .iter()
            .map(|r| {
                r.iter()
                    .enumerate()
                    .map(|(i, v)| (i, Coefficient::Residue(v.to_str_radix(16))))
                    .collect()
            })
            .collect(),
        rhs: Some(
            values
                .iter()
                .map(|r| {
                    (r.iter()
                        .zip(&expected)
                        .fold(BigUint::zero(), |s, (a, b)| s + a * b)
                        % p)
                        .to_str_radix(16)
                })
                .collect(),
        ),
    };
    let matrix = Matrix::<L>::new(&s, p, &control(width)).unwrap();
    let rhs = encode(&matrix, &s);
    let outcome = solve(&matrix, &rhs, p, 42, &mut control(width)).unwrap();
    let answer = outcome
        .answer
        .expect("known full-rank large-field system should not break down");
    s.verify(p, Mode::Solve, &answer.vector).unwrap();
    if !wide {
        assert_eq!(answer.vector, expected);
    }
    assert!(outcome.stats.independent_directions <= n);
    assert!(outcome.stats.block_scans <= 2 * n.div_ceil(width) as u64 + 2);
    outcome.stats.deflations
}
#[test]
fn published_subgroup_widths_solve_tall_and_wide_systems_and_deflate_partial_blocks() {
    let mut deflations = 0;
    for spec in ALL_CURVES {
        let p = crate::general::Group::for_curve(spec.id).order();
        if p.bits() > 9 * 64 {
            continue;
        }
        for n in [3, 5, 7, 9] {
            for width in [2, 4] {
                for wide in [false, true] {
                    deflations += match p.bits().div_ceil(64) {
                        1 => published::<1>(&p, n, width, wide),
                        2 => published::<2>(&p, n, width, wide),
                        3 => published::<3>(&p, n, width, wide),
                        4 => published::<4>(&p, n, width, wide),
                        5 => published::<5>(&p, n, width, wide),
                        6 => published::<6>(&p, n, width, wide),
                        7 => published::<7>(&p, n, width, wide),
                        8 => published::<8>(&p, n, width, wide),
                        9 => published::<9>(&p, n, width, wide),
                        _ => unreachable!(),
                    };
                }
            }
        }
    }
    assert!(deflations > 0);
}
#[test]
fn every_block_is_globally_conjugate_and_selected_directions_stay_independent() {
    let p = BigUint::from(65537u32);
    let n = 9;
    let rows = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| if i == j { (i + 1) as i64 } else { 0 })
                .collect()
        })
        .collect::<Vec<_>>();
    let system = small(n, &rows, &[1; 9]);
    let matrix = Matrix::<1>::new(&system, &p, &control(4)).unwrap();
    let mut operator = Normal {
        matrix: &matrix,
        dual: false,
        diagonal: vec![matrix.f.one; n],
        scratch: Block::zero(n, 4),
    };
    let mut rng = SplitMix64::new(42);
    let mut work = control(4);
    let mut stats = Stats::default();
    let right = vec![matrix.f.one; n];
    let mut all = Vec::<(Block<1>, Block<1>)>::new();
    let result = krylov(
        &mut operator,
        &right,
        &mut rng,
        &p,
        &mut work,
        &mut stats,
        |direction, product| {
            for (prior, prior_product) in &all {
                assert!(gram(prior, product, &matrix.f, &control(1))
                    .unwrap()
                    .iter()
                    .all(|&v| v == Uint::ZERO));
                assert!(gram(direction, prior_product, &matrix.f, &control(1))
                    .unwrap()
                    .iter()
                    .all(|&v| v == Uint::ZERO));
            }
            let width = all.iter().map(|(b, _)| b.width).sum::<usize>() + direction.width;
            let mut joined = Block::zero(n, width);
            for row in 0..n {
                let mut j = 0;
                for (b, _) in &all {
                    for k in 0..b.width {
                        joined.data[row * width + j] = b.data[row * b.width + k];
                        j += 1;
                    }
                }
                for k in 0..direction.width {
                    joined.data[row * width + j] = direction.data[row * direction.width + k];
                    j += 1;
                }
            }
            assert_eq!(
                independent(&joined, &matrix.f, &control(1)).unwrap().len(),
                width
            );
            all.push((direction.clone(), product.clone()));
        },
    )
    .unwrap()
    .unwrap();
    for (i, &x) in result.iter().enumerate() {
        assert_eq!(
            matrix
                .f
                .mul(x, matrix.f.encode(&BigUint::from((i as u32 + 1).pow(2)))),
            matrix.f.one
        );
    }
    assert_eq!(stats.independent_directions, n);
    assert!(stats.deflations > 0);
}
#[test]
fn inconsistent_projected_systems_never_certify_and_breakdowns_respect_attempt_budgets() {
    let p = BigUint::from(5u32);
    for rows in [vec![vec![1], vec![1]], vec![vec![0], vec![0]]] {
        let s = small(1, &rows, &[1, 2]);
        let matrix = Matrix::<1>::new(&s, &p, &control(4)).unwrap();
        let rhs = encode(&matrix, &s);
        for seed in 0..32 {
            assert!(solve(&matrix, &rhs, &p, seed, &mut control(4))
                .unwrap()
                .answer
                .is_none());
        }
    }
    let p = BigUint::from(3u32);
    let s = small(2, &[vec![1, 0], vec![0, 1]], &[1, 1]);
    let matrix = Matrix::<1>::new(&s, &p, &control(2)).unwrap();
    let rhs = encode(&matrix, &s);
    let seed = (0..100)
        .find(|&s| {
            solve(&matrix, &rhs, &p, s, &mut control(2))
                .unwrap()
                .answer
                .is_none()
        })
        .unwrap();
    assert!(run::<1>(&s, &p, Mode::Solve, 1, seed, &mut control(2)).is_err());
    let result = run::<1>(&s, &p, Mode::Solve, 64, seed, &mut control(2)).unwrap();
    assert!((2..=64).contains(&result.attempts));
    s.verify(&p, Mode::Solve, &result.vector).unwrap();
    let mut stop = control(4);
    stop.stop.store(true, Ordering::Relaxed);
    assert!(solve(&matrix, &rhs, &p, 42, &mut stop).is_err());
    let mut expired = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(solve(&matrix, &rhs, &p, 42, &mut expired).is_err());
    assert!(control(1).set_block_size(0).is_err());
    assert!(control(1).set_block_size(17).is_err());
}
