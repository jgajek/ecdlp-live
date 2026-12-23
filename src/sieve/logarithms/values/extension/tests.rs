use super::*;
fn column(index: u64) -> Column {
    Column::Ideal {
        side: 0,
        prime: 17 + index * 8,
        root: 2,
    }
}
fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
fn equation(index: usize, terms: &[(u64, u32)], values: &[BigUint], p: &BigUint) -> Equation {
    let terms: Vec<_> = terms
        .iter()
        .map(|&(c, v)| (column(c), BigUint::from(v) % p))
        .collect();
    let rhs = terms
        .iter()
        .map(|(c, v)| {
            let Column::Ideal { prime, .. } = c else {
                unreachable!()
            };
            &values[((prime - 17) / 8) as usize] * v
        })
        .sum::<BigUint>()
        % p;
    Equation {
        source: 0,
        index,
        terms,
        rhs,
    }
}
#[test]
fn out_of_order_recursive_relations_recover_exact_values_and_leave_cycles_unresolved() {
    for p in std::iter::once(BigUint::from(101u32)).chain(
        ecdlp_core::curves::ALL_CURVES
            .iter()
            .map(|s| crate::general::Group::for_curve(s.id).order()),
    ) {
        let values: Vec<_> = [1u32, 2, 3, 4, 5, 6]
            .into_iter()
            .map(BigUint::from)
            .collect();
        let equations = vec![
            equation(0, &[(2, 2), (3, 7)], &values, &p),
            equation(1, &[(1, 3), (2, 5)], &values, &p),
            equation(2, &[(0, 1), (1, 11)], &values, &p),
            equation(3, &[(4, 1), (5, 1)], &values, &p),
        ];
        let base = BTreeMap::from([(column(0), values[0].clone())]);
        let result = peel(&equations, base, &p, &control()).unwrap();
        assert_eq!(
            result.steps.iter().map(|s| s.equation).collect::<Vec<_>>(),
            [2, 1, 0]
        );
        for i in 0..4 {
            assert_eq!(result.logs[&column(i)], values[i as usize]);
        }
        assert_eq!(result.unresolved, 2);
        let mut bad = equations;
        bad.push(Equation {
            source: 1,
            index: 0,
            terms: vec![(column(3), 1u32.into())],
            rhs: 99u32.into(),
        });
        assert!(peel(
            &bad,
            BTreeMap::from([(column(0), values[0].clone())]),
            &p,
            &control()
        )
        .is_err());
    }
}
#[test]
fn contradictions_zero_values_and_cancelled_replays_never_invent_logs() {
    let p = 101u32.into();
    let values = vec![BigUint::zero(), BigUint::zero()];
    let equations = vec![equation(0, &[(0, 1), (1, 1)], &values, &p)];
    let result = peel(
        &equations,
        BTreeMap::from([(column(0), BigUint::zero())]),
        &p,
        &control(),
    )
    .unwrap();
    assert_eq!(result.logs[&column(1)], BigUint::zero());
    let stopped = linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(peel(&equations, BTreeMap::new(), &p, &stopped).is_err());
    let bad = vec![Equation {
        source: 0,
        index: 0,
        terms: vec![],
        rhs: 1u32.into(),
    }];
    assert!(peel(&bad, BTreeMap::new(), &p, &control()).is_err());
}

#[test]
fn source_replay_binds_dependencies_values_and_base_and_deduplicates_exact_equations() {
    // Isolated implication test with an assumed seed map. Public commands always
    // obtain Verified through the full source/rank/residual loader instead.
    let word: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-unit-class-ss36.json"
    ))
    .unwrap();
    let mut source: Snapshot = serde_json::from_value(word["source"].clone()).unwrap();
    source.rows.truncate(1);
    let unit: units::Certificate = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let (system, mut context) = construct(&source, unit).unwrap();
    let unknown = context.columns[system.rows[0][0].0].clone();
    assert!(matches!(unknown, Column::Ideal { .. }));
    context.columns.retain(|c| c != &unknown);
    let record = Record {
        schema: super::super::SCHEMA.into(),
        method: super::super::METHOD.into(),
        curve: "ss-36".into(),
        source_sha256: "0".repeat(64),
        system_sha256: "0".repeat(64),
        context_sha256: "0".repeat(64),
        solution_sha256: "0".repeat(64),
        rank_sha256: "0".repeat(64),
        field_generator: context.field_generator.clone(),
        values: vec!["0".into(); context.columns.len()],
        quartic_unit_log: "0".into(),
        quadratic_unit_log: "0".into(),
        quadratic_unit_image: ["0".into(), "0".into()],
        factor_base_logs_certified: true,
        complete_nfs: false,
    };
    let base = Verified {
        exceptional_primes: exceptional_primes(std::slice::from_ref(&source)),
        context,
        record,
    };
    let mut result = derive(
        &base,
        &[source.clone(), source.clone()],
        false,
        false,
        &control(),
    )
    .unwrap();
    assert_eq!(result.steps.len(), 1);
    assert_eq!(result.steps[0].column, unknown);
    assert_eq!(result.duplicates, 1);
    let mut proof = Proof {
        schema: SCHEMA.into(),
        base_record_sha256: digest(&base.record).unwrap(),
        polynomial_sha256: base.context.unit_maps.polynomial().digest().unwrap(),
        sources: vec![source.clone(), source],
        steps: result.steps.clone(),
        blocks: Vec::new(),
    };
    assert!(replay(&base, &proof, &control()).is_ok());
    let (compact, original_rows, retained_rows) = compact_proof(&base, &proof, &control()).unwrap();
    let (direct, direct_rows, direct_retained) =
        compact_proof_from_outcome(&base, &proof, &result, &control()).unwrap();
    assert_eq!(
        (direct_rows, direct_retained),
        (original_rows, retained_rows)
    );
    assert_eq!(digest(&direct).unwrap(), digest(&compact).unwrap());
    result.logs.insert(unknown.clone(), BigUint::from(99u32));
    assert!(compact_proof_from_outcome(&base, &proof, &result, &control()).is_err());
    assert_eq!((original_rows, retained_rows), (2, 1));
    assert_eq!(compact.sources.len(), 1);
    assert_eq!(compact.steps.len(), 1);
    assert!(replay(&base, &compact, &control()).is_ok());
    proof.steps[0].logarithm.push('0');
    assert!(replay(&base, &proof, &control()).is_err());
    proof.steps = derive(&base, &proof.sources, false, false, &control())
        .unwrap()
        .steps;
    proof.steps[0].equation = 1;
    assert!(replay(&base, &proof, &control()).is_err());
    proof.steps = derive(&base, &proof.sources, false, false, &control())
        .unwrap()
        .steps;
    proof.base_record_sha256 = "0".repeat(64);
    assert!(replay(&base, &proof, &control()).is_err());
    proof.base_record_sha256 = digest(&base.record).unwrap();
    proof.sources[0].rows[0].full_maps[0][0].push('0');
    assert!(replay(&base, &proof, &control()).is_err());
}

#[test]
fn compact_full_rank_block_keeps_only_mathematical_pivot_rows() {
    // The relations are genuine saved SS-36 rows. The seed values isolate a
    // rank-two block; public commands instead load a fully certified base.
    let word: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-unit-class-ss36.json"
    ))
    .unwrap();
    let mut source: Snapshot = serde_json::from_value(word["source"].clone()).unwrap();
    source.rows = vec![source.rows[9].clone(), source.rows[150].clone()];
    let unit: units::Certificate = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let (system, mut context) = construct(&source, unit).unwrap();
    assert_eq!(system.rows.len(), 2);
    let modulus = Supersingular::new(CurveId::from_str("ss-36").unwrap())
        .unwrap()
        .n;
    let mut unknown = None;
    for (i, a) in &system.rows[0] {
        if !matches!(context.columns[*i], Column::Ideal { .. }) {
            continue;
        }
        for (j, b) in &system.rows[0] {
            if i >= j || !matches!(context.columns[*j], Column::Ideal { .. }) {
                continue;
            }
            let Some((_, c)) = system.rows[1].iter().find(|(k, _)| k == i) else {
                continue;
            };
            let Some((_, d)) = system.rows[1].iter().find(|(k, _)| k == j) else {
                continue;
            };
            let determinant = (a.residue(&modulus).unwrap() * d.residue(&modulus).unwrap()
                + &modulus
                - b.residue(&modulus).unwrap() * c.residue(&modulus).unwrap() % &modulus)
                % &modulus;
            if !determinant.is_zero() {
                unknown = Some((context.columns[*i].clone(), context.columns[*j].clone()));
                break;
            }
        }
        if unknown.is_some() {
            break;
        }
    }
    let (first, second) = unknown.expect("real relations must form a rank-two ideal block");
    context
        .columns
        .retain(|column| column != &first && column != &second);
    let record = Record {
        schema: super::super::SCHEMA.into(),
        method: super::super::METHOD.into(),
        curve: "ss-36".into(),
        source_sha256: "0".repeat(64),
        system_sha256: "0".repeat(64),
        context_sha256: "0".repeat(64),
        solution_sha256: "0".repeat(64),
        rank_sha256: "0".repeat(64),
        field_generator: context.field_generator.clone(),
        values: vec!["0".into(); context.columns.len()],
        quartic_unit_log: "0".into(),
        quadratic_unit_log: "0".into(),
        quadratic_unit_image: ["0".into(), "0".into()],
        factor_base_logs_certified: true,
        complete_nfs: false,
    };
    let base = Verified {
        exceptional_primes: exceptional_primes(std::slice::from_ref(&source)),
        context,
        record,
    };
    let result = derive(
        &base,
        &[source.clone(), source.clone()],
        true,
        false,
        &control(),
    )
    .unwrap();
    assert!(result.steps.is_empty());
    assert_eq!(result.blocks.len(), 1);
    assert_eq!(result.blocks[0].columns.len(), 2);
    let proof = Proof {
        schema: CYCLE_SCHEMA.into(),
        base_record_sha256: digest(&base.record).unwrap(),
        polynomial_sha256: base.context.unit_maps.polynomial().digest().unwrap(),
        sources: vec![source.clone(), source],
        steps: result.steps,
        blocks: result.blocks,
    };
    let original = replay(&base, &proof, &control()).unwrap();
    let (compact, original_rows, retained_rows) = compact_proof(&base, &proof, &control()).unwrap();
    assert_eq!((original_rows, retained_rows), (4, 2));
    assert_eq!(compact.sources.len(), 1);
    assert_eq!(compact.blocks.len(), 1);
    assert_eq!(
        replay(&base, &compact, &control()).unwrap().logs,
        original.logs
    );
}
