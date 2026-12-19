use super::*;
fn control() -> Control {
    Control::new(
        Instant::now() + Duration::from_secs(120),
        Arc::new(AtomicBool::new(false)),
    )
}
#[test]
fn alternate_lattice_polynomials_preserve_all_five_fields_and_map_plans() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        let baseline = Certificate::for_curve(curve).unwrap();
        let candidates = vectors(&baseline, 3).unwrap();
        assert!(candidates.len() > 1, "{curve}");
        assert!(candidates
            .iter()
            .any(|p| p.digest().unwrap() == baseline.digest().unwrap()));
        let root = baseline.pairing_root().unwrap();
        let mut identities = BTreeSet::new();
        for p in candidates {
            assert!(identities.insert(p.digest().unwrap()));
            assert_eq!(p.pairing_root().unwrap(), root);
            p.verify().unwrap();
            crate::sieve::schirokauer::Evaluator::new(&p).unwrap();
        }
    }
}
#[test]
fn ss256_wide_lattice_search_preserves_old_certificates_and_verifies_new_ones() {
    let baseline = Certificate::for_curve("ss-256").unwrap();
    let candidates = vectors(&baseline, 4).unwrap();
    assert_eq!(candidates.len(), 24);
    let wide: Vec<_> = candidates
        .iter()
        .filter(|p| p.schema == LATTICE_WIDE_SCHEMA)
        .collect();
    assert_eq!(wide.len(), 22);
    for polynomial in &candidates {
        polynomial.verify().unwrap();
    }
    let mut mislabeled = (*wide[0]).clone();
    mislabeled.schema = LATTICE_SCHEMA.into();
    mislabeled.method = LATTICE_METHOD.into();
    assert!(mislabeled.verify().is_err());
    assert!(candidates
        .iter()
        .any(|p| p.digest().unwrap() == baseline.digest().unwrap()));
}
#[test]
fn expanded_certificates_reject_invalid_identity_multiplier_and_coefficients() {
    let baseline = Certificate::for_curve("ss-128").unwrap();
    let candidate = vectors(&baseline, 2)
        .unwrap()
        .into_iter()
        .find(|p| p.schema == LATTICE_SCHEMA)
        .unwrap();
    for i in 0..8 {
        let mut p = candidate.clone();
        match i {
            0 => p.schema = SCHEMA.into(),
            1 => p.method = METHOD.into(),
            2 => p.resultant = baseline.resultant.clone(),
            3 => p.g[0] = "0".into(),
            4 => p.g[1] = (integer(&p.g[1]).unwrap() + 1u32).to_string(),
            5 => p.g = p.g.map(|s| (integer(&s).unwrap() * 2u32).to_string()),
            6 => p.g[2] = "0".into(),
            _ => p.g[1] = (BigInt::one() << 128usize).to_string(),
        }
        assert!(p.verify().is_err(), "mutation {i}");
    }
    // Identity expansion is opt-in; old v1 certificates retain their exact bytes.
    let fixture = include_str!("../../../../fixtures/sieve-fp2-ss128.json");
    let old: Certificate = serde_json::from_str(fixture).unwrap();
    assert_eq!(
        serde_json::to_vec(&old).unwrap(),
        serde_json::to_vec(&baseline).unwrap()
    );
}
#[test]
fn fast_quadratic_roots_match_exhaustive_residues_including_bad_primes() {
    for p in factor_base::primes(53).unwrap() {
        for u in -9i32..=9 {
            for v in 1u32..=6 {
                if gcd(BigUint::from(u.unsigned_abs()), v.into()) != BigUint::one() {
                    continue;
                }
                for c in [-1, 1] {
                    let g = [BigInt::from(c * v as i32), u.into(), v.into()];
                    let r = residues(&g, u64::from(p));
                    let expected: Vec<_> = (0..u64::from(p))
                        .filter(|&x| value(r, x, u64::from(p)) == 0)
                        .collect();
                    assert_eq!(roots(r, u64::from(p)).unwrap(), expected);
                }
            }
        }
    }
}
#[test]
fn projective_expectations_match_exhaustive_prime_power_charts() {
    let control = control();
    for (u, v) in [
        (-3, 1),
        (-2, 1),
        (-1, 1),
        (0, 1),
        (1, 1),
        (2, 1),
        (3, 1),
        (1, 3),
    ] {
        let g = [BigInt::from(-v), BigInt::from(u), BigInt::from(v)];
        for p in [2u64, 3, 5, 7] {
            let mut expected = 0f64;
            let mut q = p;
            let r = residues(&g, p);
            let simple = (0..p)
                .filter(|&x| value(r, x, p) == 0 && !(r[1] + 2 * r[2] * x).is_multiple_of(p))
                .count()
                + usize::from(r[2] == 0 && r[1] != 0);
            loop {
                let r = residues(&g, q);
                let reverse = [r[2], r[1], r[0]];
                let count = (0..q).filter(|&x| value(r, x, q) == 0).count()
                    + (0..q)
                        .step_by(p as usize)
                        .filter(|&x| value(reverse, x, q) == 0)
                        .count();
                expected += count as f64 / ((q / p * (p + 1)) as f64);
                if q > POWER_BOUND / p {
                    break;
                }
                q *= p;
            }
            expected += simple as f64 * p as f64 / ((p * p - 1) * q) as f64;
            assert!(
                (local(&g, p as u32, &control).unwrap() - expected).abs() < 1e-12,
                "{u} {v} {p}"
            );
        }
    }
}
#[test]
fn deterministic_scores_keep_the_baseline_and_honor_cancellation() {
    let samples = points(1024, 64, 17);
    assert_eq!(samples, points(1024, 64, 17));
    for &(a, b) in &samples {
        assert!(a.abs() <= 1024 && (1..=1024).contains(&b));
        assert_eq!(gcd(a.unsigned_abs().into(), b.into()), BigUint::one());
    }
    let primes = factor_base::primes(31).unwrap();
    let control = control();
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        let p = Certificate::for_curve(curve).unwrap();
        let baseline = score(p.clone(), &primes, &samples, &control).unwrap().score;
        let scores: Vec<_> = vectors(&p, 2)
            .unwrap()
            .into_iter()
            .map(|p| score(p, &primes, &samples, &control).unwrap().score)
            .collect();
        assert!(scores.iter().all(|x| x.is_finite()));
        assert!(scores.into_iter().min_by(f64::total_cmp).unwrap() <= baseline);
        let expired = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
        assert!(score(p, &primes, &samples, &expired).is_err());
    }
}
