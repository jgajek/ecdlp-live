use super::*;
pub(in crate::sieve::logarithms::values) fn workspace_lift(
    base: Verified,
    directory: Option<&Path>,
    lift: &[BigInt; 2],
    control: &linear::Control,
) -> Result<Option<BigUint>> {
    let rt = Runtime::configured(base, None, directory, control)?;
    let value = rt.leaf(lift, control)?;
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
            assert_eq!(rt.leaf(lift, control)?, Some(value.clone()));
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
fn runtime() -> Runtime {
    let proof: units::Certificate = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let group = Supersingular::new(CurveId::Ss36).unwrap();
    let gen = super::super::super::generator(proof.polynomial(), &group.n).unwrap();
    let alpha = proof.polynomial().pairing_root().unwrap();
    let evaluator = Evaluator::new(proof.polynomial()).unwrap();
    let units = proof.into_anti().unwrap();
    // Reference virtual logs are checked below through actual field powers,
    // rather than trusting their origin in the larger precomputation.
    let logs = [(2, "a8781bec4"), (9, "fa55e85a1")]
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
    Runtime {
        generator: element(&gen, &group.p).unwrap(),
        kappa: BigUint::from(8u32).modinv(&group.n).unwrap(),
        group,
        alpha,
        evaluator,
        units,
        logs,
        primes: vec![17],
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
        .leaf(&[3.into(), 1.into()], &control())
        .unwrap()
        .is_none());
    rt.logs.remove(&Column::Ideal {
        side: 0,
        prime: 17,
        root: 9,
    });
    assert!(rt
        .leaf(&[2.into(), 1.into()], &control())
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
