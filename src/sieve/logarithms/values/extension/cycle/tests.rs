use super::*;
fn column(i: u64) -> Column {
    Column::Ideal {
        side: 0,
        prime: 17 + 8 * i,
        root: 2,
    }
}
fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
fn equation(i: usize, terms: &[(u64, u32)], values: &[BigUint], p: &BigUint) -> Equation {
    let rhs = terms
        .iter()
        .map(|&(c, v)| &values[c as usize] * v)
        .sum::<BigUint>()
        % p;
    Equation {
        source: 0,
        index: i,
        terms: terms
            .iter()
            .map(|&(c, v)| (column(c), BigUint::from(v)))
            .collect(),
        rhs,
    }
}
#[test]
fn full_rank_cycles_recover_all_values_and_prove_pivots_at_every_scalar_width() {
    for spec in ecdlp_core::curves::ALL_CURVES {
        let p = crate::general::Group::for_curve(spec.id).order();
        let values = vec![7u32.into(), 11u32.into(), 13u32.into()];
        let equations = vec![
            equation(0, &[(0, 1), (1, 1)], &values, &p),
            equation(1, &[(0, 1), (1, 2)], &values, &p),
            equation(2, &[(1, 1), (2, 1)], &values, &p),
        ];
        let mut outcome = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
        assert!(outcome.steps.is_empty());
        finish(&equations, &mut outcome, &p, &control()).unwrap();
        assert_eq!(outcome.blocks.len(), 1);
        assert_eq!(outcome.blocks[0].pivots.len(), 3);
        assert_eq!(outcome.unresolved, 0);
        for (i, value) in values.iter().enumerate() {
            assert_eq!(outcome.logs[&column(i as u64)], *value);
        }
        let x = &p - 2u32;
        let y = &p - 3u32;
        let signed = vec![
            Equation {
                source: 1,
                index: 0,
                terms: vec![(column(0), 1u32.into()), (column(1), 1u32.into())],
                rhs: (&x + &y) % &p,
            },
            Equation {
                source: 1,
                index: 1,
                terms: vec![(column(0), 1u32.into()), (column(1), &p - 1u32)],
                rhs: (&x + &p - &y) % &p,
            },
        ];
        let mut outcome = peel(&signed, BTreeMap::new(), &p, &control()).unwrap();
        finish(&signed, &mut outcome, &p, &control()).unwrap();
        assert_eq!(outcome.logs[&column(0)], x);
        assert_eq!(outcome.logs[&column(1)], y);
        let values: Vec<_> = [7u32, 11, 13, 17].into_iter().map(BigUint::from).collect();
        let mixed = vec![
            equation(0, &[(0, 1), (1, 1)], &values, &p),
            equation(1, &[(1, 1), (2, 1), (3, 1)], &values, &p),
            equation(2, &[(2, 1), (3, 2)], &values, &p),
        ];
        let mut outcome = peel(
            &mixed,
            BTreeMap::from([(column(0), values[0].clone())]),
            &p,
            &control(),
        )
        .unwrap();
        assert_eq!(outcome.steps.len(), 1);
        finish(&mixed, &mut outcome, &p, &control()).unwrap();
        assert_eq!(outcome.blocks.len(), 1);
        assert_eq!(outcome.unresolved, 0);
        assert_eq!(outcome.logs[&column(2)], values[2]);
        assert_eq!(outcome.logs[&column(3)], values[3]);
    }
}
#[test]
fn singular_and_oversized_components_stay_unresolved_and_contradictions_fail() {
    let p = 101u32.into();
    let values = vec![7u32.into(), 11u32.into()];
    let mut equations = vec![
        equation(0, &[(0, 1), (1, 1)], &values, &p),
        equation(1, &[(0, 2), (1, 2)], &values, &p),
    ];
    let mut outcome = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
    finish(&equations, &mut outcome, &p, &control()).unwrap();
    assert!(outcome.blocks.is_empty());
    assert_eq!(outcome.unresolved, 2);
    equations[1].rhs += 1u32;
    let mut outcome = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
    assert!(finish(&equations, &mut outcome, &p, &control()).is_err());
    let large = Equation {
        source: 0,
        index: 0,
        terms: (0..129).map(|i| (column(i), 1u32.into())).collect(),
        rhs: 0u32.into(),
    };
    let mut outcome = peel(&[large], BTreeMap::new(), &p, &control()).unwrap();
    let large = Equation {
        source: 0,
        index: 0,
        terms: (0..129).map(|i| (column(i), 1u32.into())).collect(),
        rhs: 0u32.into(),
    };
    finish(&[large], &mut outcome, &p, &control()).unwrap();
    assert!(outcome.blocks.is_empty());
    assert_eq!(outcome.unresolved, 129);
    let stopped = linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(finish(&[], &mut outcome, &p, &stopped).is_err());
    let values: Vec<_> = (1..=6u32).map(BigUint::from).collect();
    let mixed = vec![
        equation(0, &[(0, 1), (1, 1)], &values, &p),
        equation(1, &[(0, 1), (1, 2)], &values, &p),
        equation(2, &[(2, 1), (3, 1)], &values, &p),
        equation(3, &[(4, 1), (5, 1)], &values, &p),
        equation(4, &[(4, 1), (5, 2)], &values, &p),
    ];
    let mut outcome = peel(&mixed, BTreeMap::new(), &p, &control()).unwrap();
    finish(&mixed, &mut outcome, &p, &control()).unwrap();
    assert_eq!(outcome.blocks.len(), 2);
    assert_eq!(outcome.unresolved, 2);
    assert!(!outcome.logs.contains_key(&column(2)) && !outcome.logs.contains_key(&column(3)));
}
#[test]
fn pivot_order_and_original_residual_checks_cover_rectangular_components() {
    let p = 101u32.into();
    let values = vec![0u32.into(), 11u32.into(), 13u32.into()];
    let mut equations = vec![
        equation(0, &[(1, 1), (2, 1)], &values, &p),
        equation(1, &[(0, 1), (2, 1)], &values, &p),
        equation(2, &[(0, 1), (1, 2), (2, 3)], &values, &p),
        equation(3, &[(0, 2), (1, 1)], &values, &p),
        equation(4, &[(0, 1), (1, 1), (2, 1)], &values, &p),
    ];
    let mut outcome = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
    finish(&equations, &mut outcome, &p, &control()).unwrap();
    assert_eq!(outcome.blocks.len(), 1);
    assert_eq!(outcome.logs[&column(0)], BigUint::zero());
    equations[4].rhs += 1u32;
    let mut outcome = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
    assert!(finish(&equations, &mut outcome, &p, &control()).is_err());
}

#[test]
fn underdetermined_component_certifies_only_coordinates_independent_of_free_logs() {
    for spec in ecdlp_core::curves::ALL_CURVES {
        let p = crate::general::Group::for_curve(spec.id).order();
        let values: Vec<_> = [7u32, 11, 13, 17].into_iter().map(BigUint::from).collect();
        // A and B are fixed by the first two rows. The third row connects
        // them to C and D, whose individual values remain undetermined.
        let equations = vec![
            equation(0, &[(0, 1), (1, 1)], &values, &p),
            equation(1, &[(0, 1), (1, 2)], &values, &p),
            equation(2, &[(1, 1), (2, 1), (3, 1)], &values, &p),
        ];
        let mut old = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
        finish(&equations, &mut old, &p, &control()).unwrap();
        assert!(old.blocks.is_empty());
        let mut outcome = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
        finish_partial(&equations, &mut outcome, &p, &control()).unwrap();
        assert_eq!(outcome.blocks.len(), 1);
        assert!(outcome.blocks[0].partial);
        assert_eq!(outcome.blocks[0].pivots.len(), 3);
        assert_eq!(outcome.blocks[0].columns, vec![column(0), column(1)]);
        assert_eq!(outcome.unresolved, 2);
        assert_eq!(outcome.logs[&column(0)], values[0]);
        assert_eq!(outcome.logs[&column(1)], values[1]);
        assert!(!outcome.logs.contains_key(&column(2)));
        assert!(!outcome.logs.contains_key(&column(3)));
        let encoded = serde_json::to_vec(&outcome.blocks[0]).unwrap();
        let decoded: Block = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, outcome.blocks[0]);
        assert_eq!(schema_for_blocks(&outcome.blocks), PARTIAL_SCHEMA);
    }
}

#[test]
fn partial_rank_logs_match_exhaustive_small_field_solution_sets() {
    let p = BigUint::from(5u32);
    let expected: Vec<_> = [0u32, 1, 2, 3].into_iter().map(BigUint::from).collect();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    for _ in 0..200 {
        let count = (seed % 6 + 1) as usize;
        let mut equations = Vec::new();
        for index in 0..count {
            let mut terms = Vec::new();
            for column in 0..4 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let coefficient = (seed >> 32) as u32 % 5;
                if coefficient != 0 {
                    terms.push((column, coefficient));
                }
            }
            equations.push(equation(index, &terms, &expected, &p));
        }
        let mut outcome = peel(&equations, BTreeMap::new(), &p, &control()).unwrap();
        finish_partial(&equations, &mut outcome, &p, &control()).unwrap();
        let mut possibilities = vec![BTreeSet::new(); 4];
        for assignment in 0..625u32 {
            let mut value = assignment;
            let mut coordinates = [0u32; 4];
            for coordinate in &mut coordinates {
                *coordinate = value % 5;
                value /= 5;
            }
            if equations.iter().all(|row| {
                let sum: u32 = row
                    .terms
                    .iter()
                    .map(|(column, coefficient)| {
                        let Column::Ideal { prime, .. } = column else {
                            unreachable!()
                        };
                        coordinates[((prime - 17) / 8) as usize]
                            * coefficient.to_u32_digits().first().copied().unwrap_or(0)
                    })
                    .sum();
                sum % 5 == row.rhs.to_u32_digits().first().copied().unwrap_or(0)
            }) {
                for (set, coordinate) in possibilities.iter_mut().zip(coordinates) {
                    set.insert(coordinate);
                }
            }
        }
        for (i, set) in possibilities.iter().enumerate() {
            assert!(!set.is_empty());
            let certified = outcome.logs.get(&column(i as u64));
            if set.len() == 1 {
                assert_eq!(certified, Some(&BigUint::from(*set.first().unwrap())));
            } else {
                assert!(certified.is_none(), "free coordinate was certified");
            }
        }
    }
}
