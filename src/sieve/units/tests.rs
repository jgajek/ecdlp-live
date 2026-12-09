use super::*;

fn replay_control() -> super::super::linear::Control {
    let mut control = super::super::linear::Control::new(
        Instant::now() + Duration::from_secs(120),
        Arc::new(AtomicBool::new(false)),
    );
    control.set_threads(3).unwrap();
    control
}
#[test]
fn unit_replay_keeps_pell_and_relation_results_with_the_callers_budget() {
    for encoded in [
        include_str!("../../../fixtures/sieve-unit-maps-ss-36.json"),
        include_str!("../../../fixtures/sieve-unit-class-ss36.json"),
    ] {
        let proof: Witness = serde_json::from_str(encoded).unwrap();
        let before = serde_json::to_vec(&proof).unwrap();
        let legacy = proof.clone().into_anti(None).unwrap();
        let control = replay_control();
        let controlled = proof.clone().into_anti(Some(&control)).unwrap();
        assert_eq!(legacy.alpha, controlled.alpha);
        assert_eq!(legacy.inverse, controlled.inverse);
        assert_eq!(legacy.order, controlled.order);
        assert_eq!(
            proof.quadratic_field_image(None).unwrap(),
            proof.quadratic_field_image(Some(&control)).unwrap()
        );
        assert_eq!(before, serde_json::to_vec(&controlled.proof).unwrap());
        assert_eq!(control.applications, 0);
    }
}
#[test]
fn unit_replay_refuses_expired_or_cancelled_callers_without_a_fresh_budget() {
    for encoded in [
        include_str!("../../../fixtures/sieve-unit-maps-ss-36.json"),
        include_str!("../../../fixtures/sieve-unit-class-ss36.json"),
    ] {
        let proof: Witness = serde_json::from_str(encoded).unwrap();
        let stopped = super::super::linear::Control::new(
            Instant::now() + Duration::from_secs(120),
            Arc::new(AtomicBool::new(true)),
        );
        let expired =
            super::super::linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
        for control in [stopped, expired] {
            let message = match proof.clone().into_anti(Some(&control)) {
                Ok(_) => panic!("unit replay reset the caller's budget"),
                Err(error) => error.to_string(),
            };
            assert!(message.contains("stopped before a verified result"));
            assert!(proof
                .quadratic_field_image(Some(&control))
                .unwrap_err()
                .to_string()
                .contains("stopped before a verified result"));
        }
    }
}

#[test]
fn relation_normalization_preserves_legacy_bytes_and_the_same_unit_character() {
    let pell: Certificate =
        serde_json::from_str(include_str!("../../../fixtures/sieve-unit-maps-ss-36.json")).unwrap();
    let encoded = serde_json::to_vec(&pell).unwrap();
    let legacy = Witness::Pell(Box::new(pell.clone()));
    assert_eq!(encoded, serde_json::to_vec(&legacy).unwrap());
    let decoded: Witness = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(encoded, serde_json::to_vec(&decoded).unwrap());
    let relation: Witness =
        serde_json::from_str(include_str!("../../../fixtures/sieve-unit-class-ss36.json")).unwrap();
    let group = crate::pairing::Supersingular::new(CurveId::Ss36).unwrap();
    let raw =
        super::super::number(&pell.quadratic.as_ref().unwrap().full_vector[1], &group.n).unwrap();
    let maps = Evaluator::new(pell.polynomial()).unwrap();
    let old = legacy.into_anti(None).unwrap();
    let new = relation.into_anti(None).unwrap();
    for (a, b) in [(1, 0), (0, 1), (1, 1), (2, 1), (-2, 3)] {
        let input = [BigInt::from(a), BigInt::from(b)];
        let full = [
            maps.side_vector(0, &input).unwrap(),
            maps.side_vector(1, &input).unwrap(),
        ];
        let x = old.project(&full).unwrap();
        let y = new.project(&full).unwrap();
        assert_eq!(x[0], y[0]);
        assert_eq!(&x[1] * &raw % &group.n, y[1]);
    }
    assert_eq!(&old.alpha * &raw % &group.n, new.alpha);
    let h = (&group.p * &group.p - 1u32) / &group.n;
    assert_eq!(
        new.proof
            .quadratic_field_image(None)
            .unwrap()
            .pow(&h, &group.p),
        old.proof
            .quadratic_field_image(None)
            .unwrap()
            .pow(&(&h * raw.modinv(&group.n).unwrap()), &group.p)
    );
}
use num_traits::Zero;
fn certificate(
    polynomial: Polynomial,
    state: State,
    steps: u64,
    period_complete: bool,
) -> Certificate {
    let plan = Plan::new(&polynomial).unwrap();
    let (quartic, coefficients, quadratic) = plan.maps(&state, period_complete).unwrap();
    let complete =
        quartic.projection.is_some() && quadratic.as_ref().is_some_and(|x| x.projection.is_some());
    Certificate {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        polynomial_sha256: polynomial.digest().unwrap(),
        polynomial,
        steps,
        state,
        period_complete,
        quadratic_norm: period_complete.then_some(if steps & 1 == 0 { 1 } else { -1 }),
        quadratic_residue_coefficients: coefficients,
        quartic,
        quadratic,
        complete,
        stop_reason: if period_complete {
            if complete {
                "complete"
            } else {
                "zero-unit-map"
            }
        } else {
            "work-limit"
        }
        .into(),
    }
}
#[test]
fn fixed_residue_convergents_match_exact_pell_units_at_all_widths() {
    fn check_scalar<const L: usize>(modulus: &BigUint) {
        let f = Field::<L>::new(modulus);
        for a in [0, 1, 2, u128::from(u64::MAX), 1u128 << 64, u128::MAX] {
            for x in [
                BigUint::zero(),
                BigUint::one(),
                modulus / 2u32,
                modulus - 1u32,
            ] {
                let b = modulus - 2u32;
                let actual = scalar_add(&f, fixed::uint(&x), a, fixed::uint(&b));
                assert_eq!(fixed::integer(actual), (x * BigUint::from(a) + b) % modulus);
            }
        }
    }
    let polynomial = Polynomial::for_curve("ss-36").unwrap();
    let mut plan = Plan::new(&polynomial).unwrap();
    for modulus in [
        BigUint::from(101u32).pow(2),
        plan.modulus.clone(),
        ((BigUint::one() << 127usize) - 1u32).pow(2),
    ] {
        plan.modulus = modulus;
        match plan.modulus.bits() {
            0..=64 => check_scalar::<1>(&plan.modulus),
            65..=128 => check_scalar::<2>(&plan.modulus),
            _ => check_scalar::<4>(&plan.modulus),
        }
        for d in 2..300u128 {
            let root = BigUint::from(d).sqrt().to_u128().unwrap();
            if root * root == d {
                continue;
            }
            plan.d = d;
            plan.root = root;
            let (state, steps, complete) = walk(&plan, &plan.initial(), 0, 10000, None).unwrap();
            assert!(complete);
            // Independent exact BigInt convergents and quadratic irrational recurrence.
            let (mut m, mut denominator, mut a) =
                (BigInt::zero(), BigInt::one(), BigInt::from(root));
            let (mut p, mut oldp, mut q, mut oldq) =
                (BigInt::one(), BigInt::zero(), BigInt::zero(), BigInt::one());
            for _ in 0..steps {
                (p, oldp) = (&a * &p + &oldp, p);
                (q, oldq) = (&a * &q + &oldq, q);
                m = &denominator * &a - &m;
                denominator = (BigInt::from(d) - &m * &m) / denominator;
                a = (BigInt::from(root) + &m) / &denominator;
            }
            assert_eq!(
                &p * &p - BigInt::from(d) * &q * &q,
                BigInt::from(if steps & 1 == 0 { 1 } else { -1 })
            );
            for (value, expected) in state.convergents.iter().zip([p, oldp, q, oldq]) {
                assert_eq!(
                    super::super::number(value, &plan.modulus).unwrap(),
                    expected.to_biguint().unwrap() % &plan.modulus
                );
            }
        }
    }
}
#[test]
fn compact_ss36_unit_certificate_has_exact_maps_and_rejects_forgery() {
    let polynomial = Polynomial::for_curve("ss-36").unwrap();
    let plan = Plan::new(&polynomial).unwrap();
    let (state, steps, complete) = walk(&plan, &plan.initial(), 0, 1_000_000, None).unwrap();
    assert_eq!(steps, 508820);
    assert!(complete);
    let cert = certificate(polynomial, state, steps, complete);
    assert!(cert.complete);
    cert.verify().unwrap();
    assert!(serde_json::to_vec(&cert).unwrap().len() < 4096);
    let mut bad = cert.clone();
    bad.steps += 1;
    assert!(bad.verify().is_err());
    let mut bad = cert.clone();
    bad.state.m = "0".into();
    assert!(bad.verify().is_err());
    let mut bad = cert.clone();
    bad.state.convergents[0] = "0".into();
    assert!(bad.verify().is_err());
    let mut bad = cert.clone();
    bad.quadratic_residue_coefficients = Some(["0".into(), "0".into()]);
    assert!(bad.verify().is_err());
    let mut bad = cert.clone();
    bad.quartic.projection = None;
    assert!(bad.verify().is_err());
    let mut bad = cert.clone();
    bad.quadratic.as_mut().unwrap().full_vector[0] = "0".into();
    assert!(bad.verify().is_err());
    let mut bad = cert;
    bad.complete = false;
    assert!(bad.verify().is_err());
}
#[test]
fn partial_prefix_resume_cancellation_and_deadline_never_certify_a_unit() {
    let polynomial = Polynomial::for_curve("ss-128").unwrap();
    let plan = Plan::new(&polynomial).unwrap();
    let (first, steps, done) = walk(&plan, &plan.initial(), 0, 1000, None).unwrap();
    assert!(!done);
    let partial = certificate(polynomial, first.clone(), steps, done);
    assert!(!partial.complete);
    partial.verify().unwrap();
    let (resumed, n, done) = walk(&plan, &first, steps, 2000, None).unwrap();
    let (direct, _, _) = walk(&plan, &plan.initial(), 0, 2000, None).unwrap();
    assert_eq!(resumed, direct);
    assert_eq!(n, 2000);
    assert!(!done);
    let stop = Arc::new(AtomicBool::new(true));
    let mut control = Control {
        deadline: Instant::now() + Duration::from_secs(1),
        stop,
        reason: None,
    };
    let (state, n, done) = walk(&plan, &first, steps, 2000, Some(&mut control)).unwrap();
    assert_eq!(state, first);
    assert_eq!(n, steps);
    assert!(!done);
    assert_eq!(control.reason, Some("interrupted"));
    control.stop.store(false, Ordering::Relaxed);
    control.reason = None;
    control.deadline = Instant::now();
    let (_, n, _) = walk(&plan, &first, steps, 2000, Some(&mut control)).unwrap();
    assert_eq!(n, steps);
    assert_eq!(control.reason, Some("time-limit"));
}
