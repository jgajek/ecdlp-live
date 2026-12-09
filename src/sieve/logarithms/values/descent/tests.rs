use super::*;
pub(in crate::sieve::logarithms::values) fn workspace_lift(
    base: Verified,
    directory: Option<&Path>,
    lift: &[BigInt; 2],
    control: &linear::Control,
) -> Result<Option<BigUint>> {
    let rt = Runtime::configured(base, None, directory, control)?;
    // These callers specifically exercise quartic recursive jobs, even if an
    // independently smooth quadratic representation could bypass the forest.
    let value = rt.leaf_side(0, lift, rt.norms(lift)[0].clone(), true, control)?;
    if let Some(value) = &value {
        let a = residue(&lift[0], &rt.group.p);
        let b = residue(&lift[1], &rt.group.p);
        let image = Fp2 {
            re: (a + &b * &rt.alpha.re) % &rt.group.p,
            im: b * &rt.alpha.im % &rt.group.p,
        };
        let h = (&rt.group.p * &rt.group.p - 1u32) / &rt.group.n;
        assert_eq!(
            rt.generator.pow(&(&h * value), &rt.group.p),
            image.pow(&h, &rt.group.p)
        );
        if let Some(dir) = directory {
            rt.remember(&image, value, cache::Purpose::Field, control)?;
            assert_eq!(rt.search(&image, 0, 999, control)?, (value.clone(), 0));
            let before = std::fs::read(dir.join("extension.json"))?;
            assert_eq!(
                rt.leaf_side(0, lift, rt.norms(lift)[0].clone(), true, control)?,
                Some(value.clone())
            );
            assert_eq!(std::fs::read(dir.join("extension.json"))?, before);
        }
    }
    Ok(value)
}
pub(in crate::sieve::logarithms::values) fn workspace_cached_curve(
    base: Verified,
    directory: &Path,
    control: &linear::Control,
) -> Result<()> {
    let rt = Runtime::configured(base, None, Some(directory), control)?;
    curve::test_cached_curve(&rt, control)
}
fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
pub(super) fn runtime() -> Runtime {
    let proof: units::Certificate = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let group = Supersingular::new(CurveId::Ss36).unwrap();
    let gen = super::super::super::generator(proof.polynomial(), &group.n).unwrap();
    let alpha = proof.polynomial().pairing_root().unwrap();
    let evaluator = Evaluator::new(proof.polynomial()).unwrap();
    let quadratic = proof.polynomial().polynomials().unwrap()[1].clone();
    let exceptions = relations::exceptional::Rules::new(&quadratic).unwrap();
    let units = proof.into_anti(None).unwrap();
    // Reference virtual logs are checked below through actual field powers,
    // rather than trusting their origin in the larger precomputation.
    let mut logs: BTreeMap<_, _> = [(2, "a8781bec4"), (9, "fa55e85a1")]
        .into_iter()
        .map(|(r, v)| {
            (
                Column::Ideal {
                    side: 0,
                    prime: 17,
                    root: r,
                },
                BigUint::parse_bytes(v.as_bytes(), 16).unwrap(),
            )
        })
        .collect();
    let v: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-recursive-descent-ss36.json"
    ))
    .unwrap();
    let mut primes = [vec![17], vec![2]];
    let quadratic_vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-quadratic-log-vectors-ss36.json"
    ))
    .unwrap();
    for entry in v["known"]
        .as_array()
        .unwrap()
        .iter()
        .chain(quadratic_vectors["known"].as_array().unwrap())
    {
        let column: Column = serde_json::from_value(entry["column"].clone()).unwrap();
        if matches!(
            column,
            Column::Ideal { side: 1, .. }
                | Column::QuadraticExceptional { .. }
                | Column::QuadraticUnit {}
        ) {
            Runtime::register(&mut primes, &column);
            let previous = logs.insert(
                column,
                BigUint::parse_bytes(entry["logarithm"].as_str().unwrap().as_bytes(), 16).unwrap(),
            );
            if let Some(previous) = previous {
                assert_eq!(
                    previous,
                    BigUint::parse_bytes(entry["logarithm"].as_str().unwrap().as_bytes(), 16)
                        .unwrap()
                );
            }
        }
    }
    let source: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-unit-class-ss36.json"
    ))
    .unwrap();
    let source: Snapshot = serde_json::from_value(source["source"].clone()).unwrap();
    primes[1].extend(exceptional_primes(&[source]));
    primes[1].sort_unstable();
    primes[1].dedup();
    Runtime {
        generator: element(&gen, &group.p).unwrap(),
        kappa: [
            BigUint::from(8u32).modinv(&group.n).unwrap(),
            logs[&Column::QuadraticUnit {}].clone(),
        ],
        alpha_half: &units.alpha * BigUint::from(2u32).modinv(&group.n).unwrap() % &group.n,
        quadratic,
        exceptions,
        group,
        alpha,
        evaluator,
        units,
        logs,
        primes,
        forest: None,
    }
}
#[test]
fn smooth_leaf_unit_corrections_and_signed_ideals_match_exact_field_images() {
    let mut rt = runtime();
    let h = (&rt.group.p * &rt.group.p - 1u32) / &rt.group.n;
    for (a, b) in [(1, 0), (0, 1), (1, 1), (-1, 1), (2, 1), (2, -1), (-2, 1)] {
        let lift = [BigInt::from(a), BigInt::from(b)];
        let value = rt.leaf(&lift, &control()).unwrap().unwrap();
        let x = residue(&lift[0], &rt.group.p);
        let y = residue(&lift[1], &rt.group.p);
        let image = Fp2 {
            re: (x + &y * &rt.alpha.re) % &rt.group.p,
            im: y * &rt.alpha.im % &rt.group.p,
        };
        assert_eq!(
            rt.generator.pow(&(&h * value), &rt.group.p),
            image.pow(&h, &rt.group.p)
        );
    }
    assert!(rt
        .leaf_side(0, &[3.into(), 1.into()], 82u32.into(), false, &control())
        .unwrap()
        .is_none());
    rt.logs.remove(&Column::Ideal {
        side: 0,
        prime: 17,
        root: 9,
    });
    assert!(rt
        .leaf_side(0, &[2.into(), 1.into()], 17u32.into(), false, &control())
        .unwrap()
        .is_none());
    let cancelled = linear::Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(true)),
    );
    assert!(rt.leaf(&[3.into(), 1.into()], &cancelled).is_err());
}
#[test]
fn result_certificates_check_subgroup_and_cofactor_elements_for_all_ss_fields() {
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let polynomial = polynomial::Certificate::for_curve(curve).unwrap();
        let group = Supersingular::new(CurveId::from_str(curve).unwrap()).unwrap();
        let gen = super::super::super::generator(&polynomial, &group.n).unwrap();
        let g = element(&gen, &group.p).unwrap();
        for value in [0u32, 1, 123456789] {
            let image = g.pow(&value.into(), &group.p).multiply(
                &Fp2 {
                    re: 7u32.into(),
                    im: BigUint::zero(),
                },
                &group.p,
            );
            let mut proof = Proof {
                schema: SCHEMA.into(),
                polynomial: polynomial.clone(),
                element: [image.re.to_str_radix(16), image.im.to_str_radix(16)],
                logarithm: BigUint::from(value).to_str_radix(16),
            };
            verify(&proof).unwrap();
            proof.logarithm = (BigUint::from(value) + 1u32).to_str_radix(16);
            assert!(verify(&proof).is_err());
        }
        let wrong = Proof {
            schema: SCHEMA.into(),
            polynomial,
            element: ["0".into(), "0".into()],
            logarithm: "0".into(),
        };
        assert!(verify(&wrong).is_err());
    }
}
#[test]
fn torsion_results_and_stopped_or_exhausted_searches_never_invent_logs() {
    let rt = runtime();
    assert_eq!(
        rt.search(&Fp2::one(), 1, 42, &control()).unwrap(),
        (BigUint::zero(), 0)
    );
    assert!(rt.search(&rt.generator, 0, 42, &control()).is_err());
    let expired = linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(rt.search(&rt.generator, 1, 42, &expired).is_err());
}

#[test]
fn shifted_nontrivial_target_search_lifts_a_known_torsion_factor() {
    let rt = runtime();
    // Independently calculated negative of the seed-42 initial shift modulo ell.
    // alpha is an eighth root of unity, hence has zero ell-primary logarithm.
    let expected = BigUint::parse_bytes(b"72c5523de", 16).unwrap();
    let h = (&rt.group.p * &rt.group.p - 1u32) / &rt.group.n;
    assert_eq!(rt.alpha.pow(&h, &rt.group.p), Fp2::one());
    let input = rt
        .alpha
        .multiply(&rt.generator.pow(&expected, &rt.group.p), &rt.group.p);
    assert_ne!(input.pow(&h, &rt.group.p), Fp2::one());
    assert_eq!(rt.search(&input, 1, 42, &control()).unwrap(), (expected, 1));
}

#[test]
fn quadratic_denominators_fixed_factors_and_signed_lifts_match_actual_field_powers() {
    let rt = runtime();
    let control = control();
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-quadratic-log-vectors-ss36.json"
    ))
    .unwrap();
    let required: BTreeSet<_> = vectors["lifts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| {
            (
                pair[0].as_i64().unwrap() as i32,
                pair[1].as_i64().unwrap() as i32,
            )
        })
        .collect();
    let h = (&rt.group.p * &rt.group.p - 1u32) / &rt.group.n;
    let (mut recovered, mut additional, mut exceptional) = (0, 0, 0);
    for a in -40i32..=40 {
        for b in 1..=24i32 {
            let lift = [BigInt::from(a), BigInt::from(b)];
            let (mut x, mut y) = (a.unsigned_abs(), b as u32);
            while y != 0 {
                (x, y) = (y, x % y);
            }
            if x != 1 {
                continue;
            }
            let norms = rt.norms(&lift);
            let Some(value) = rt
                .leaf_side(1, &lift, norms[1].clone(), false, &control)
                .unwrap()
            else {
                assert!(
                    !required.contains(&(a, b)),
                    "known quadratic lift {a},{b} was rejected"
                );
                continue;
            };
            let image = Fp2 {
                re: (residue(&lift[0], &rt.group.p) + BigUint::from(b as u32) * &rt.alpha.re)
                    % &rt.group.p,
                im: BigUint::from(b as u32) * &rt.alpha.im % &rt.group.p,
            };
            assert_eq!(
                rt.generator.pow(&(&h * &value), &rt.group.p),
                image.pow(&h, &rt.group.p),
                "lift {a},{b}"
            );
            // Scaling/sign normalization has no ell-primary field log.
            let scale = -BigInt::from((BigUint::one() << 130usize) + 3u32);
            assert_eq!(
                rt.leaf(&[&lift[0] * &scale, &lift[1] * &scale], &control)
                    .unwrap(),
                Some(value)
            );
            recovered += 1;
            exceptional += usize::from(rt.primes[1].iter().any(|&q| {
                (&norms[1] % q).is_zero()
                    && matches!(
                        rt.factor_term(1, &lift, q, {
                            let mut rest = norms[1].clone();
                            let mut e = 0;
                            while (&rest % q).is_zero() {
                                rest /= q;
                                e += 1;
                            }
                            e
                        })
                        .unwrap(),
                        Some((Column::QuadraticExceptional { .. }, _, _))
                    )
            }));
            additional += usize::from(
                rt.leaf_side(0, &lift, norms[0].clone(), false, &control)
                    .unwrap()
                    .is_none(),
            );
        }
    }
    assert!(recovered >= 100, "only {recovered} quadratic leaves");
    assert!(
        exceptional >= 83,
        "only {exceptional} leaves using exceptional logs"
    );
    assert!(
        additional > 10,
        "only {additional} leaves beyond the quartic route"
    );
    assert!(rt
        .leaf(&[BigInt::zero(), BigInt::zero()], &control)
        .is_err());
    assert!(rt
        .leaf(&[BigInt::from(rt.group.p.clone()), 0.into()], &control)
        .is_err());
}
