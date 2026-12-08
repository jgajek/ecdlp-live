use super::*;

#[test]
fn sieve_batch_reuses_setup_proves_products_and_distinguishes_work_from_global_stops() {
    let batch = Batch::new().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + Duration::from_secs(60);
    for n in [
        1u128,
        2,
        3,
        6,
        1u128 << 120,
        10007u128.pow(2),
        10007 * 10009,
        100000007u128 * 999999999961,
    ] {
        let result = batch
            .factor(n, 1_000_000, 42, deadline, stop.clone())
            .unwrap();
        let BatchResult::Complete(factors) = result else {
            panic!("bounded batch did not factor {n}");
        };
        assert_eq!(
            factors
                .iter()
                .map(|&(p, e)| u128::from(p).pow(e))
                .product::<u128>(),
            n
        );
        for (p, _) in factors {
            assert!(prime64_reference(&p.into()));
        }
    }
    // Wide prime certification recursively factors the even integer n-1;
    // this must work even with an empty trial-prime list. The wide prime
    // itself cannot be returned as a 64-bit large-prime factor.
    for n in [(1u128 << 89) - 1, (1u128 << 127) - 1] {
        assert!(matches!(
            batch
                .factor(n, 1_000_000, 42, deadline, stop.clone())
                .unwrap(),
            BatchResult::Unresolved
        ));
    }
    assert!(matches!(
        batch
            .factor(100160063, 1, 42, deadline, stop.clone())
            .unwrap(),
        BatchResult::Unresolved
    ));
    assert!(matches!(
        batch
            .factor(100160063, 100000, 42, Instant::now(), stop.clone())
            .unwrap(),
        BatchResult::Stopped
    ));
    stop.store(true, Ordering::Relaxed);
    assert!(matches!(
        batch.factor(1, 100000, 42, deadline, stop.clone()).unwrap(),
        BatchResult::Stopped
    ));
    assert!(batch.factor(0, 100000, 42, deadline, stop).is_err());
    assert_eq!(Arc::strong_count(&batch.plan), 1);
}

#[test]
fn initial_split_batch_handles_wide_products_and_refuses_unproved_or_oversize_factors() {
    let batch = Batch::new().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + Duration::from_secs(60);
    // Odd nonsquares force the wider screening/rho path, not just square roots.
    for exponent in [17u32, 33, 65, 97] {
        let n = BigUint::from(17u32).pow(exponent) * 19u32;
        let BatchResult::Complete(factors) = batch
            .factor_big(&n, 1_000_000, 42, deadline, stop.clone())
            .unwrap()
        else {
            panic!("did not factor wide initial split of {} bits", n.bits());
        };
        assert_eq!(factors, vec![(17, exponent), (19, 1)]);
    }
    let too_wide = BigUint::one() << (8 * crypto_bigint::Word::BITS);
    assert!(matches!(
        batch
            .factor_big(&too_wide, 100000, 42, deadline, stop.clone())
            .unwrap(),
        BatchResult::Unresolved
    ));
    assert!(matches!(
        batch
            .factor_big(&too_wide, 100000, 42, Instant::now(), stop.clone())
            .unwrap(),
        BatchResult::Stopped
    ));
    assert!(batch
        .factor_big(&BigUint::zero(), 100000, 42, deadline, stop)
        .is_err());
}

fn engine(work: u64) -> Engine {
    Engine {
        work: Work::new(work, 60, Arc::new(AtomicBool::new(false))),
        rng: SplitMix64::new(42),
        small: super::super::factor_base::primes(1000).unwrap().into(),
        proofs: BTreeMap::new(),
        splits: BTreeMap::new(),
        method: Method::Auto,
        ecm: Arc::new(ecm::Plan::new(2000, 20000, 64).unwrap()),
    }
}
fn compute(n: &BigUint, work: u64) -> Certificate {
    calculate(n.clone(), BTreeMap::new(), vec![n.clone()], engine(work)).unwrap()
}
fn resume(cert: &Certificate, work: u64) -> Certificate {
    let mut e = engine(work);
    e.proofs = cert.verify().unwrap();
    e.rng = SplitMix64::new(cert.next_seed);
    e.splits = cert
        .splits
        .iter()
        .map(|s| (integer(&s.number).unwrap(), integer(&s.divisor).unwrap()))
        .collect();
    calculate(
        integer(&cert.number).unwrap(),
        cert.factors
            .iter()
            .map(|f| (integer(&f.prime).unwrap(), f.exponent))
            .collect(),
        cert.unresolved
            .iter()
            .map(|s| integer(s).unwrap())
            .collect(),
        e,
    )
    .unwrap()
}
fn factors(cert: &Certificate) -> Vec<(BigUint, u32)> {
    cert.factors
        .iter()
        .map(|f| (integer(&f.prime).unwrap(), f.exponent))
        .collect()
}

#[test]
fn small_primes_and_64_bit_pseudoprimes_match_exact_sieve_and_reference() {
    let primes = super::super::factor_base::primes(10000).unwrap();
    let mut work = engine(100000000).work;
    for n in 0u32..4096 {
        let expected = primes.binary_search(&n).is_ok();
        let n = BigUint::from(n);
        assert_eq!(screen(&n, &mut work), Some(expected));
        assert_eq!(prime64_reference(&n), expected);
    }
    for n in [
        561u64,
        1105,
        1729,
        3215031751,
        341550071728321,
        3825123056546413051,
        u64::MAX,
    ] {
        let n = BigUint::from(n);
        assert_eq!(screen(&n, &mut work), Some(false));
        assert!(!prime64_reference(&n));
    }
    let prime = BigUint::from(18446744073709551557u64);
    assert_eq!(screen(&prime, &mut work), Some(true));
    assert!(compute(&prime, 10000).complete);
}

fn arithmetic<const L: usize>(n: BigUint) {
    let arithmetic = Arithmetic::<L>::new(&n);
    let mut work = engine(10000000).work;
    let mut rng = SplitMix64::new(71);
    for _ in 0..16 {
        let bytes: Vec<_> = (0..4).flat_map(|_| rng.next_u64().to_le_bytes()).collect();
        let a = BigUint::from_bytes_le(&bytes) % &n;
        let e = BigUint::from(rng.next_u64());
        let power = arithmetic.power(&a, &e, &mut work).unwrap();
        assert_eq!(arithmetic.field.decode(power), a.modpow(&e, &n));
    }
    let n1 = &n - 1u32;
    let q = BigUint::from(2u32);
    for a in [2u64, 3, 17] {
        let ordinary = BigUint::from(a);
        let fermat = ordinary.modpow(&n1, &n) == BigUint::one();
        let valid = fermat
            && gcd(
                (ordinary.modpow(&(&n1 / &q), &n) + &n - 1u32) % &n,
                n.clone(),
            )
            .is_one();
        assert_eq!(arithmetic.witness(&q, a, &mut work), Some((valid, !fermat)));
    }
}
#[test]
fn montgomery_composite_moduli_and_witnesses_match_independent_modpow_at_limb_boundaries() {
    arithmetic::<1>((BigUint::one() << 64usize) - 1u32);
    arithmetic::<2>((BigUint::one() << 65usize) - 1u32);
    arithmetic::<2>((BigUint::one() << 128usize) - 1u32);
    arithmetic::<3>((BigUint::one() << 129usize) - 1u32);
    arithmetic::<3>((BigUint::one() << 192usize) - 1u32);
    arithmetic::<4>((BigUint::one() << 193usize) - 1u32);
    arithmetic::<4>((BigUint::one() << 256usize) - 1u32);
    arithmetic::<5>((BigUint::one() << 257usize) - 1u32);
    arithmetic::<6>((BigUint::one() << 384usize) - 1u32);
    arithmetic::<7>((BigUint::one() << 385usize) - 1u32);
    arithmetic::<8>((BigUint::one() << 512usize) - 1u32);
}

#[test]
fn native_brent_splits_semiprimes_and_exact_squares_without_accepting_a_composite_factor() {
    let p = BigUint::from(1000000007u32);
    let q = BigUint::from(1000000009u32);
    let n = &p * &q;
    let cert = compute(&n, 10000000);
    assert!(cert.complete);
    assert_eq!(factors(&cert), vec![(p.clone(), 1), (q.clone(), 1)]);
    assert!(!cert.splits.is_empty());
    cert.verify().unwrap();
    let square = compute(&(&p * &p), 100000);
    assert!(square.complete);
    assert_eq!(factors(&square), vec![(p, 2)]);
    let two = compute(&(BigUint::one() << 255usize), 1000);
    assert!(two.complete);
    assert_eq!(factors(&two), vec![(BigUint::from(2u32), 255)]);
}

#[test]
fn forced_ecm_finds_a_medium_factor_and_proves_both_resulting_primes() {
    let p = BigUint::from(140737488355333u64);
    let q = (BigUint::one() << 89usize) - 1u32;
    let n = &p * &q;
    let mut e = engine(10000000);
    e.method = Method::Ecm;
    let certificate = calculate(n.clone(), BTreeMap::new(), vec![n], e).unwrap();
    assert!(certificate.complete);
    assert_eq!(factors(&certificate), vec![(p, 1), (q, 1)]);
    certificate.verify().unwrap();
    let prime = BigUint::from(10007u32);
    let n = prime.pow(3);
    let mut e = engine(1000000);
    e.method = Method::Ecm;
    let certificate = calculate(n.clone(), BTreeMap::new(), vec![n], e).unwrap();
    assert!(certificate.complete);
    assert_eq!(factors(&certificate), vec![(prime, 3)]);
}

#[test]
fn wide_primes_have_checkable_pocklington_proofs_and_strong_pseudoprimes_are_never_certified() {
    for bits in [89usize, 127] {
        let prime = (BigUint::one() << bits) - 1u32;
        let cert = compute(&prime, 5000000);
        assert!(cert.complete, "{}", serde_json::to_string(&cert).unwrap());
        assert_eq!(factors(&cert), vec![(prime.clone(), 1)]);
        assert!(
            cert.prime_proofs
                .iter()
                .any(|p| p.number == prime.to_string()
                    && matches!(p.proof, Proof::Pocklington { .. }))
        );
        cert.verify().unwrap();
    }
    let composite = integer("318665857834031151167461").unwrap();
    assert_eq!(
        composite,
        BigUint::from(399165290221u64) * BigUint::from(798330580441u64)
    );
    let mut e = engine(500000);
    assert_eq!(screen(&composite, &mut e.work), Some(true));
    assert!(!matches!(e.certify(&composite, 0), Verdict::Prime));
    assert!(!e.proofs.contains_key(&composite));
    let mut fake = compute(&BigUint::from(2u32), 100);
    fake.prime_proofs[0] = PrimeProof {
        number: composite.to_string(),
        proof: Proof::DeterministicMr64,
    };
    assert!(fake.verify().is_err());
}

#[test]
fn budgets_cancellation_resume_and_cached_splits_preserve_the_exact_input_product() {
    let n = (BigUint::one() << 20usize) * 125u32 * 1000000007u32 * 1000000009u32;
    let mut cert = compute(&n, 0);
    assert!(!cert.complete);
    assert_eq!(cert.unresolved, vec![n.to_string()]);
    assert_eq!(cert.work_used, 0);
    for budget in [20, 10000, 10000000] {
        cert = resume(&cert, budget);
        cert.verify().unwrap();
        assert!(cert.work_used <= budget);
    }
    assert!(cert.complete);
    assert_eq!(
        factors(&cert),
        vec![
            (BigUint::from(2u32), 20),
            (BigUint::from(5u32), 3),
            (BigUint::from(1000000007u32), 1),
            (BigUint::from(1000000009u32), 1)
        ]
    );
    assert!(resume(&cert, 0).complete);
    for interrupted in [true, false] {
        let mut e = engine(1000000);
        if interrupted {
            e.work.stop.store(true, Ordering::Relaxed);
        } else {
            e.work.deadline = Instant::now();
        }
        let cert = calculate(n.clone(), BTreeMap::new(), vec![n.clone()], e).unwrap();
        assert!(!cert.complete);
        assert_eq!(cert.unresolved, vec![n.to_string()]);
        assert_eq!(
            cert.stop_reason,
            if interrupted {
                "interrupted"
            } else {
                "time-limit"
            }
        );
    }
    // Restore a completed split but no certified factors: no rho work should be
    // repeated, even when the original split arose inside an n-1 proof attempt.
    let p = BigUint::from(1000000007u32);
    let q = BigUint::from(1000000009u32);
    let n = &p * &q;
    let mut e = engine(10000);
    e.splits.insert(n.clone(), p.clone());
    let cert = calculate(n.clone(), BTreeMap::new(), vec![n], e).unwrap();
    assert!(cert.complete);
    assert!(cert.work_used < 10000);
}

#[test]
fn certificate_tampering_and_structural_limits_fail_closed() {
    let n = (BigUint::one() << 89usize) - 1u32;
    let cert = compute(&n, 5000000);
    let original = serde_json::to_value(&cert).unwrap();
    for (key, value) in [
        ("number", serde_json::json!("3")),
        ("complete", serde_json::json!(false)),
        ("remainder", serde_json::json!("2")),
        ("schema", serde_json::json!("future")),
        ("factors", serde_json::json!([])),
    ] {
        let mut changed = original.clone();
        changed[key] = value;
        let changed: Certificate = serde_json::from_value(changed).unwrap();
        assert!(changed.verify().is_err());
    }
    for attack in 0..6 {
        let mut changed = cert.clone();
        let parent = changed
            .prime_proofs
            .iter_mut()
            .find(|p| p.number == n.to_string())
            .unwrap();
        if let Proof::Pocklington { divisors } = &mut parent.proof {
            match attack {
                0 => divisors[0].witness = "1".into(),
                1 => divisors[0].exponent = 256,
                2 => divisors[0].prime = "99991".into(),
                3 => divisors.push(divisors[0].clone()),
                4 => divisors.clear(),
                _ => {
                    let a = integer(&divisors[0].witness).unwrap();
                    divisors[0].witness = (&a * &a % &n).to_string();
                }
            }
        }
        assert!(changed.verify().is_err());
    }
    let mut changed = cert.clone();
    changed.prime_proofs.reverse();
    assert!(changed.verify().is_err());
    let mut changed = cert.clone();
    changed.factors[0].exponent = 257;
    assert!(changed.verify().is_err());
    for (number, divisor) in [("15", "4"), ("15", "15"), ("15", "1")] {
        let mut changed = cert.clone();
        changed.splits.push(Split {
            number: number.into(),
            divisor: divisor.into(),
        });
        assert!(changed.verify().is_err());
    }
    let mut changed = original.clone();
    changed["unknown"] = serde_json::json!(true);
    assert!(serde_json::from_value::<Certificate>(changed).is_err());
    for text in ["0", "-1", "+1", "01", " 1", "1 ", "1.0"] {
        assert!(integer(text).is_err());
    }
    assert!(integer(&(BigUint::one() << 256usize).to_string()).is_err());
    assert!(compute(&BigUint::one(), 0).complete);
    let mut e = engine(10000);
    let primes = super::super::factor_base::primes(10000).unwrap();
    for &p in primes.iter().take(MAX_PROOFS) {
        e.proofs.insert(BigUint::from(p), Proof::DeterministicMr64);
    }
    let p = BigUint::from(primes[MAX_PROOFS]);
    e.small = vec![p.to_u32().unwrap()].into();
    let n = &p * &p;
    let partial = e.factor(vec![n.clone()], None, 0);
    assert_eq!(e.proofs.len(), MAX_PROOFS);
    assert_eq!(partial.pending, vec![n]);
    assert_eq!(e.work.reason, Some("proof-limit"));
}
