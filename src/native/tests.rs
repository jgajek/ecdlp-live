use super::*;
use ecdlp_core::curves::ALL_CURVES;

#[test]
fn ed448_model_matches_published_base_point_and_independent_doubling() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/ed448-model.json")).unwrap();
    assert_eq!(
        fixture["schema"],
        "ecdlp-participant/ed448-weierstrass-model/v1"
    );
    let value = |text: &serde_json::Value| {
        BigUint::parse_bytes(text.as_str().unwrap().as_bytes(), 16).unwrap()
    };
    let point = |name: &str| (value(&fixture[name][0]), value(&fixture[name][1]));
    let group = general::Group::Ed448;
    let model = Model::new(CurveId::Ed448, &group.generator()).unwrap();
    assert_eq!(model.p, value(&fixture["p"]));
    assert_eq!(model.a, value(&fixture["a"]));
    assert_eq!(model.b, value(&fixture["b"]));
    assert_eq!(model.generator, point("generator"));
    assert_eq!(
        model
            .encode_reference(&group.scale(&group.generator(), &2u32.into()))
            .unwrap(),
        Some(point("double"))
    );
    assert_eq!(
        model
            .encode_reference(&group.scale(&group.generator(), &group.order()))
            .unwrap(),
        None
    );
}

fn invariant<const L: usize, const C: u32>(engine: &Engine<L, C>, w: Walk<L>) {
    let a = engine.s.decode(w.a);
    let b = engine.s.decode(w.b);
    let q = engine.model.group.plus(
        &engine
            .model
            .group
            .scale(&engine.model.group.generator(), &a),
        &engine.model.group.scale(&engine.model.target, &b),
    );
    let expected = engine.model.encode_reference(&q).unwrap();
    let actual = if w.is_infinity() {
        None
    } else {
        Some((engine.f.decode(w.x), engine.f.decode(w.y)))
    };
    assert_eq!(actual, expected);
}
fn check_engine<const L: usize, const C: u32>(model: Model) {
    for orbit in [Orbit::None, Orbit::Negation, Orbit::Endomorphism] {
        let engine = Engine::<L, C>::new(model.clone(), orbit).unwrap();
        let g = engine.encode(Some(model.generator.clone()), &1u32.into(), &0u32.into());
        let target = engine.encode(Some(model.q.clone()), &0u32.into(), &1u32.into());
        invariant(&engine, g);
        invariant(&engine, target);
        let neg = Walk {
            x: g.x,
            y: engine.f.neg(g.y),
            a: engine.s.neg(g.a),
            b: Uint::ZERO,
        };
        assert!(engine.raw_add(g, neg).is_infinity());
        invariant(&engine, engine.raw_add(g, g));
        assert_eq!(engine.raw_add(Walk::infinity(), g), g);
        let mut rng = SplitMix64::new(42);
        let table: Vec<_> = (0..BRANCHES).map(|_| engine.seed(&mut rng)).collect();
        let mut walks: Vec<_> = (0..8).map(|_| engine.seed(&mut rng)).collect();
        let mut scratch = Scratch::new(walks.len());
        let mut forced = vec![false; walks.len()];
        for iteration in 0..16 {
            forced.fill(false);
            if iteration == 0 {
                forced[2] = true;
            }
            let expected: Vec<_> = walks
                .iter()
                .enumerate()
                .map(|(i, &w)| {
                    if forced[i] {
                        engine.canonical(engine.raw_add(w, w))
                    } else {
                        engine.step(w, &table)
                    }
                })
                .collect();
            engine.batch(&mut walks, &table, &forced, &mut scratch);
            assert_eq!(walks, expected, "orbit {orbit:?}");
        }
        for w in walks {
            invariant(&engine, w);
            if !w.is_infinity() {
                assert!(engine.valid(w));
            }
        }
        let d = BigUint::from(1234567u32);
        let left = engine.encode(Some(model.q.clone()), &d, &0u32.into());
        let right = engine.encode(Some(model.q.clone()), &0u32.into(), &1u32.into());
        assert_eq!(engine.recover(right, left), Some(d.clone()));
        assert_eq!(engine.recover(right, right), None);
        assert_eq!(
            recover_from_anchors(&engine, right, Some(right), Some(left)),
            Some(d)
        );
    }
}
#[test]
fn all_catalog_native_models_batches_and_orbits_match_reference() {
    for spec in ALL_CURVES {
        if !supported(spec.id) {
            let group = general::Group::for_curve(spec.id);
            if spec.id == CurveId::FourQ {
                assert!(Model::new(spec.id, &group.generator()).is_err());
            } else {
                let model = Model::new(spec.id, &group.generator()).unwrap();
                assert!(model.p.bits().max(model.n.bits()) > 9 * u64::from(Word::BITS));
            }
            continue;
        }
        let group = general::Group::for_curve(spec.id);
        let target = group.scale(&group.generator(), &1234567u32.into());
        let model = Model::new(spec.id, &target).unwrap();
        assert_eq!(
            model.encode_reference(&group.generator()).unwrap(),
            Some(model.generator.clone())
        );
        let cubic = model.cubic_automorphism().unwrap();
        assert_eq!(
            cubic.is_some(),
            matches!(
                spec.id,
                CurveId::Secp144k1
                    | CurveId::Secp256k1
                    | CurveId::Bn96
                    | CurveId::Bn128
                    | CurveId::Bn254
                    | CurveId::Bls12381
                    | CurveId::Bls12184
                    | CurveId::Bls12256
                    | CurveId::Bls24509
            )
        );
        match model
            .p
            .bits()
            .max(model.n.bits())
            .div_ceil(u64::from(Word::BITS))
        {
            1 => check_engine::<1, 0>(model),
            2 => check_engine::<2, 0>(model),
            3 => check_engine::<3, 0>(model),
            4 => check_engine::<4, 0>(model),
            5 => check_engine::<5, 0>(model),
            6 => check_engine::<6, 0>(model),
            7 => check_engine::<7, 0>(model),
            8 => check_engine::<8, 0>(model),
            9 => check_engine::<9, 0>(model),
            _ => panic!("unsupported width"),
        }
    }
}

#[test]
fn crandall_models_batches_and_orbits_match_original_curve_arithmetic() {
    for id in [
        CurveId::Ecdlp36,
        CurveId::Ecdlp52,
        CurveId::Ecdlp64,
        CurveId::Ecdlp80,
        CurveId::Ecdlp96,
        CurveId::Ss36,
        CurveId::Ss52,
    ] {
        let group = general::Group::for_curve(id);
        let target = group.scale(&group.generator(), &1234567u32.into());
        let model = Model::new(id, &target).unwrap();
        match id {
            CurveId::Ecdlp36 => check_engine::<1, 36>(model),
            CurveId::Ecdlp52 => check_engine::<1, 52>(model),
            CurveId::Ecdlp64 => check_engine::<1, 64>(model),
            CurveId::Ecdlp80 => check_engine::<2, 80>(model),
            CurveId::Ecdlp96 => check_engine::<2, 96>(model),
            CurveId::Ss36 => check_engine::<1, 38>(model),
            CurveId::Ss52 => check_engine::<1, 54>(model),
            _ => unreachable!(),
        }
    }
}

#[test]
fn crandall_checkpoint_resumes_and_rejects_montgomery_transition_state() {
    let id = CurveId::Ecdlp80;
    let group = general::Group::for_curve(id);
    let target = group.scale(&group.generator(), &1234567u32.into());
    let path = std::env::temp_dir().join(format!("crandall-rho-test-{}.json", std::process::id()));
    let options = |limit| Options {
        threads: 1,
        dp_bits: 1,
        seed: 42,
        seconds: 10,
        max_points: limit,
        checkpoint: Some(&path),
        orbit: Orbit::Negation,
    };
    let first = solve_crandall(id, &target, options(4)).unwrap();
    assert_eq!(first.dps, 4);
    let second = solve_crandall(id, &target, options(8)).unwrap();
    assert_eq!(second.dps, 8);
    assert!(second.ops >= first.ops);
    assert!(solve(id, &target, options(8)).is_err());
    fs::remove_file(&path).unwrap();
    solve(id, &target, options(4)).unwrap();
    assert!(solve_crandall(id, &target, options(8)).is_err());
    fs::remove_file(path).unwrap();
}
#[test]
fn native_rho_completes_nontrivial_36_bit_solves_with_and_without_negation() {
    let group = general::Group::for_curve(CurveId::Ecdlp36);
    let secret = BigUint::from(0x123456789u64);
    let target = group.scale(&group.generator(), &secret);
    for orbit in [Orbit::None, Orbit::Negation] {
        let stats = solve(
            CurveId::Ecdlp36,
            &target,
            Options {
                threads: 2,
                dp_bits: 6,
                seed: 42,
                seconds: 30,
                max_points: 100000,
                checkpoint: None,
                orbit,
            },
        )
        .unwrap();
        assert_eq!(
            stats.scalar,
            Some(secret.clone()),
            "{orbit:?}: {}",
            stats.reason
        );
    }
}
#[test]
fn native_rho_escapes_long_cycles_with_sparse_distinguished_points() {
    // A 2^-30 DP rule exercises the long-cycle escape path. Whether one of
    // those random collisions reveals the log before a wall-clock deadline is
    // platform dependent; the preceding test requires a complete solve.
    // Leave enough time for unoptimized CI builds to reach the escape path.
    let group = general::Group::for_curve(CurveId::Ecdlp36);
    let secret = BigUint::from(0x123456789u64);
    let target = group.scale(&group.generator(), &secret);
    for orbit in [Orbit::None, Orbit::Negation] {
        let stats = solve(
            CurveId::Ecdlp36,
            &target,
            Options {
                threads: 1,
                dp_bits: 30,
                seed: 42,
                seconds: 60,
                max_points: 1000,
                checkpoint: None,
                orbit,
            },
        )
        .unwrap();
        assert!(
            stats.cycle_escapes > 0 || stats.scalar.is_some(),
            "{orbit:?}: {}",
            stats.reason
        );
        if let Some(scalar) = stats.scalar {
            assert_eq!(&scalar, &secret, "{orbit:?}: {}", stats.reason);
        }
    }
}
#[test]
fn native_mov_fields_batches_and_coefficients_match_pairing_reference() {
    for id in [
        CurveId::Ss36,
        CurveId::Ss52,
        CurveId::Ss128,
        CurveId::Ss192,
        CurveId::Ss256,
        CurveId::Ss320,
        CurveId::Ss384,
        CurveId::Ss512,
        CurveId::Ss512Trapdoor,
    ] {
        let group = general::Group::for_curve(id);
        let target = group.scale(&group.generator(), &1234567u32.into());
        let model = Model::mov(id, &target).unwrap();
        match model
            .p
            .bits()
            .max(model.n.bits())
            .div_ceil(u64::from(Word::BITS))
        {
            1 => check_engine::<1, 0>(model),
            2 => check_engine::<2, 0>(model),
            3 => check_engine::<3, 0>(model),
            4 => check_engine::<4, 0>(model),
            5 => check_engine::<5, 0>(model),
            6 => check_engine::<6, 0>(model),
            8 => check_engine::<8, 0>(model),
            _ => panic!("unexpected supersingular field width"),
        }
    }
}
#[test]
fn native_mov_completes_a_nontrivial_36_bit_solve() {
    let id = CurveId::Ss36;
    let group = general::Group::for_curve(id);
    let secret = BigUint::from(0x123456789u64) % group.order();
    let target = group.scale(&group.generator(), &secret);
    let stats = solve_mov(
        id,
        &target,
        Options {
            threads: 2,
            dp_bits: 6,
            seed: 42,
            seconds: 30,
            max_points: 100000,
            checkpoint: None,
            orbit: Orbit::Negation,
        },
    )
    .unwrap();
    assert_eq!(stats.scalar, Some(secret));
}
#[test]
fn native_checkpoints_bind_orbit_target_and_limits_and_detect_corruption() {
    let group = general::Group::for_curve(CurveId::Secp256k1);
    let target = group.scale(&group.generator(), &1234567u32.into());
    let path = std::env::temp_dir().join(format!("native-rho-test-{}.json", std::process::id()));
    let options = |limit| Options {
        threads: 1,
        dp_bits: 1,
        seed: 42,
        seconds: 10,
        max_points: limit,
        checkpoint: Some(&path),
        orbit: Orbit::Endomorphism,
    };
    let first = solve(CurveId::Secp256k1, &target, options(4)).unwrap();
    assert_eq!(first.reason, "point limit");
    assert_eq!(first.dps, 4);
    let second = solve(CurveId::Secp256k1, &target, options(8)).unwrap();
    assert_eq!(second.dps, 8);
    assert!(second.ops >= first.ops);
    let other = group.scale(&group.generator(), &1234568u32.into());
    assert!(solve(CurveId::Secp256k1, &other, options(8)).is_err());
    let wrong = Options {
        orbit: Orbit::None,
        ..options(8)
    };
    assert!(solve(CurveId::Secp256k1, &target, wrong).is_err());
    assert!(solve(CurveId::Secp256k1, &target, options(4)).is_err());
    let mut envelope: Envelope = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    envelope.snapshot.ops += 1;
    fs::write(&path, serde_json::to_vec(&envelope).unwrap()).unwrap();
    assert!(solve(CurveId::Secp256k1, &target, options(8)).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn mov_checkpoints_resume_and_reject_the_elliptic_curve_representation() {
    let id = CurveId::Ss128;
    let group = general::Group::for_curve(id);
    let target = group.scale(&group.generator(), &1234567u32.into());
    let path = std::env::temp_dir().join(format!("native-mov-test-{}.json", std::process::id()));
    let options = |limit| Options {
        threads: 1,
        dp_bits: 1,
        seed: 42,
        seconds: 10,
        max_points: limit,
        checkpoint: Some(&path),
        orbit: Orbit::Negation,
    };
    let first = solve_mov(id, &target, options(4)).unwrap();
    assert_eq!(first.reason, "point limit");
    assert_eq!(first.dps, 4);
    let second = solve_mov(id, &target, options(8)).unwrap();
    assert_eq!(second.dps, 8);
    assert!(second.ops >= first.ops);
    assert!(solve(id, &target, options(8)).is_err());
    fs::remove_file(path).unwrap();
}
