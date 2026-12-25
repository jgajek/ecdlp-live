use super::*;
use num_traits::ToPrimitive;
use std::{
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};
fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(120),
        Arc::new(AtomicBool::new(false)),
    )
}
#[test]
fn binary_gcd_matches_euclidean_gcd_for_large_inputs() {
    let mut rng = SplitMix64::new(0x6c9d_1a73_52e4_b810);
    for (a, b) in [
        (BigUint::zero(), BigUint::zero()),
        (BigUint::zero(), BigUint::one()),
        (BigUint::one(), BigUint::zero()),
        (BigUint::one(), BigUint::one()),
    ] {
        assert_eq!(gcd_binary(a.clone(), b.clone()), gcd(a, b));
    }
    for width in [1, 8, 32, 64, 128, 256] {
        for _ in 0..64 {
            let mut a_bytes = vec![0u8; width];
            let mut b_bytes = vec![0u8; width];
            for (a, b) in a_bytes.iter_mut().zip(&mut b_bytes) {
                *a = rng.next_u64() as u8;
                *b = rng.next_u64() as u8;
            }
            let a = BigUint::from_bytes_le(&a_bytes);
            let b = BigUint::from_bytes_le(&b_bytes);
            assert_eq!(gcd_binary(a.clone(), b.clone()), gcd(a.clone(), b.clone()));
            assert_eq!(gcd_binary(&a << 37, &b << 37), gcd(a, b) << 37);
        }
    }
}
#[test]
fn quartic_norms_match_independent_fraction_free_resultants() {
    let mut rng = SplitMix64::new(444);
    let f = [1.into(), 0.into(), 0.into(), 0.into(), 1.into()];
    for _ in 0..512 {
        let v: Vector = std::array::from_fn(|_| BigInt::from((rng.next_u64() % 15) as i64 - 7));
        let mut polynomial = v.to_vec();
        while polynomial.len() > 1 && polynomial.last().unwrap().is_zero() {
            polynomial.pop();
        }
        let exact = crate::sieve::polynomial::resultant(&f, &polynomial).unwrap();
        assert_eq!(&norm(&v), exact.magnitude());
    }
    assert!(norm(&std::array::from_fn(|_| BigInt::zero())).is_zero());
    for bits in [32, 48, 64, 80, 96, 128, 160] {
        for _ in 0..64 {
            let v: Vector = std::array::from_fn(|_| {
                let word = BigInt::from(rng.next_u64());
                let magnitude: BigInt = (word << (bits - 32)) + BigInt::from(rng.next_u64());
                if rng.next_u64() & 1 == 0 {
                    magnitude
                } else {
                    -magnitude
                }
            });
            assert_eq!(norm(&v), norm_bigint(&v));
        }
    }
}
#[test]
fn squarefree_product_screen_removes_powers_and_matches_trial_division() {
    let c = control();
    let product = Product::new(&[17, 3, 5, 17], true, &c).unwrap();
    for value in 0..20000u32 {
        let mut n = value;
        if n > 0 {
            for q in [2, 3, 5, 17] {
                while n % q == 0 {
                    n /= q;
                }
            }
        }
        assert_eq!(
            product.smooth(&BigUint::from(value), &c).unwrap(),
            value > 0 && n == 1
        );
    }
    let power = BigUint::from(17u32).pow(70) * BigUint::from(3u32).pow(9);
    assert!(product.smooth(&power, &c).unwrap());
    assert!(!product.smooth(&(power * 19u32), &c).unwrap());
    let empty = Product::new(&[], false, &c).unwrap();
    assert!(empty.smooth(&1u32.into(), &c).unwrap());
    assert!(!empty.smooth(&2u32.into(), &c).unwrap());
    let stopped = linear::Control::new(
        Instant::now() + Duration::from_secs(10),
        Arc::new(AtomicBool::new(true)),
    );
    assert!(product.smooth(&1u32.into(), &stopped).is_err());
    assert!(Product::new(&[], false, &stopped).is_err());
}
#[test]
fn batched_smoothness_cofactors_match_independent_trial_division() {
    let c = control();
    let product = Product::new(&[17, 3, 5, 17, 29], true, &c).unwrap();
    for start in (0..4096u64).step_by(16) {
        let norms: Vec<_> = (start..start + 16).map(BigUint::from).collect();
        let actual = product.cofactors(norms.iter(), &c).unwrap();
        let mut profile = [0u128; 7];
        let profiled = product
            .cofactors_with_profile(norms.iter(), &c, Some(&mut profile))
            .unwrap();
        assert_eq!(profiled, actual);
        assert_eq!(
            product
                .cofactors_with_profile_mode(norms.iter(), &c, None, true)
                .unwrap(),
            actual
        );
        assert_eq!(
            product
                .cofactors_with_profile_mode(norms.iter(), &c, None, false)
                .unwrap(),
            actual
        );
        assert_eq!(profile[0], 1);
        assert_eq!(profile[1], norms.len() as u128);
        for (offset, cofactor) in actual.into_iter().enumerate() {
            let mut expected = start + offset as u64;
            if expected != 0 {
                for q in [2, 3, 5, 17, 29] {
                    while expected.is_multiple_of(q) {
                        expected /= q;
                    }
                }
            }
            assert_eq!(cofactor, BigUint::from(expected));
        }
    }
    let power = BigUint::from(17u32).pow(70) * BigUint::from(3u32).pow(9);
    assert_eq!(
        product
            .cofactors([power.clone(), &power * 19u32, BigUint::zero()].iter(), &c)
            .unwrap(),
        [BigUint::one(), BigUint::from(19u32), BigUint::zero()]
    );
    let repeated = [
        &power * 19u32,
        &power * 19u32,
        power.clone(),
        &power * 19u32,
    ];
    assert_eq!(
        product.cofactors(repeated.iter(), &c).unwrap(),
        [19u32.into(), 19u32.into(), 1u32.into(), 19u32.into()]
    );
    assert_eq!(
        product
            .cofactors_with_profile_mode(repeated.iter(), &c, None, true)
            .unwrap(),
        [19u32.into(), 19u32.into(), 1u32.into(), 19u32.into()]
    );
}
#[test]
fn simple_ideal_hensel_valuations_reconstruct_multi_root_norms_and_powers() {
    let c = control();
    let roots = [2u64, 8, 9, 15];
    let samples: Vec<Vector> = vec![
        [-4, 0, 1, 0],
        [-8, 12, -6, 1],
        [-2, 1, 0, 0],
        // 155 is the lift of the root 2 modulo 17^2 of x^4 + 1.
        [-155, 1, 0, 0],
    ]
    .into_iter()
    .map(|v| v.map(BigInt::from))
    .collect();
    for v in samples {
        let mut remaining = norm(&v);
        let mut exponent = 0;
        while (&remaining % 17u32).is_zero() {
            remaining /= 17u32;
            exponent += 1;
        }
        assert!(exponent > 0);
        let actual: Vec<_> = roots
            .iter()
            .map(|&r| valuation(&v, 17, r, exponent, &c).unwrap())
            .collect();
        assert_eq!(actual.iter().sum::<u32>(), exponent);
        if v[3] == BigInt::one() {
            assert_eq!(actual[0], 3);
        }
        if v[0] == BigInt::from(-155) {
            assert!(actual[0] >= 2);
        }
    }
    assert!(valuation(&[1.into(), 0.into(), 0.into(), 0.into()], 17, 3, 1, &c).is_err());
    assert!(valuation(
        &[1.into(), 0.into(), 0.into(), 0.into()],
        17,
        2,
        u32::MAX,
        &c
    )
    .is_err());
}
#[test]
fn recursive_quartic_roots_match_exhaustive_small_prime_roots_and_orbits() {
    for q in 3..1000u64 {
        if (2..q).any(|d| d * d <= q && q.is_multiple_of(d)) {
            continue;
        }
        let actual = ordinary_roots(q).unwrap();
        let expected = (0..q)
            .filter(|&r| (u128::from(r).pow(4) + 1) % u128::from(q) == 0)
            .collect::<Vec<_>>();
        assert_eq!(
            actual
                .as_ref()
                .map(|roots| roots.iter().map(|x| x.0).collect::<Vec<_>>()),
            (!expected.is_empty()).then_some(expected)
        );
        if let Some(roots) = actual {
            assert_eq!(roots.len(), 4);
            for (root, column, sign) in roots {
                assert_eq!(orbit(0, q, root).unwrap(), (column, sign));
            }
        }
    }
}
#[test]
fn independently_factored_quartic_terms_reproduce_certified_field_logs() {
    let runtime = super::super::tests::runtime();
    let prepared = Prepared::new(&runtime, &control()).unwrap();
    let c = control();
    let h = (&runtime.group.p * &runtime.group.p - 1u32) / &runtime.group.n;
    for vector in [[-4, 0, 1, 0], [-8, 12, -6, 1], [-2, 1, 0, 0]] {
        let lift = vector.map(BigInt::from);
        let mut remaining = norm(&lift).to_u64().unwrap();
        let mut factors = Vec::new();
        let mut q = 2u64;
        while q <= remaining / q {
            let mut exponent = 0;
            while remaining.is_multiple_of(q) {
                remaining /= q;
                exponent += 1;
            }
            if exponent != 0 {
                factors.push((q, exponent));
            }
            q += 1;
        }
        if remaining != 1 {
            factors.push((remaining, 1));
        }
        let terms = factored_terms(&lift, &factors, &c).unwrap().unwrap();
        let mut sum = BigUint::zero();
        for (column, exponent, sign) in terms {
            let value = runtime.logs.get(&column).unwrap();
            let term = value * exponent % &runtime.group.n;
            sum = if sign < 0 {
                (sum + &runtime.group.n - term) % &runtime.group.n
            } else {
                (sum + term) % &runtime.group.n
            };
        }
        let map = runtime.evaluator.side_vector(0, &lift).unwrap();
        let lambda = runtime.units.project_side(0, &map).unwrap();
        let logarithm = (sum + &runtime.kappa[0] * lambda) % &runtime.group.n;
        assert_eq!(
            prepared.leaf(&runtime, &lift, &c).unwrap(),
            Some(logarithm.clone())
        );
        assert_eq!(
            runtime.generator.pow(&(&h * logarithm), &runtime.group.p),
            image(&lift, &runtime.alpha, &runtime.group.p).pow(&h, &runtime.group.p)
        );
    }
}
#[test]
fn a_single_missing_quartic_ideal_keeps_an_exact_linear_log_equation() {
    let mut runtime = super::super::tests::runtime();
    let c = control();
    let lift = [-2, 1, 0, 0].map(BigInt::from);
    let complete = Prepared::new(&runtime, &c)
        .unwrap()
        .leaf(&runtime, &lift, &c)
        .unwrap()
        .unwrap();
    let terms = factored_terms(&lift, &[(17, 1)], &c).unwrap().unwrap();
    assert_eq!(terms.len(), 1);
    let (column, exponent, sign) = &terms[0];
    assert_eq!(*exponent, 1);
    let missing_value = runtime.logs.remove(column).unwrap();
    let prepared = Prepared::new(&runtime, &c).unwrap();
    assert!(prepared.leaf(&runtime, &lift, &c).unwrap().is_none());
    let Some(LiftLog::OneMissing {
        known,
        column: actual_column,
        coefficient,
    }) = prepared
        .leaf_candidate(&ReadOnly::from(&runtime), &lift, &norm(&lift), &c)
        .unwrap()
    else {
        panic!("the lift should expose exactly one missing ideal")
    };
    assert_eq!(&actual_column, column);
    assert_eq!(coefficient, i64::from(*sign));
    let reconstructed = if coefficient < 0 {
        (&known + &runtime.group.n - &missing_value) % &runtime.group.n
    } else {
        (&known + &missing_value) % &runtime.group.n
    };
    assert_eq!(reconstructed, complete);

    // With no q=17 logarithm at all, the product filter leaves a proved
    // one-prime cofactor; the exact root valuation yields the same equation.
    runtime.logs.retain(|column, _| column.prime() != Some(17));
    runtime.primes = [Vec::new(), Vec::new()];
    for column in runtime.logs.keys() {
        Runtime::register(&mut runtime.primes, column);
    }
    for primes in &mut runtime.primes {
        primes.sort_unstable();
        primes.dedup();
    }
    let no_q = Prepared::new(&runtime, &c).unwrap();
    let Some(LiftLog::OneMissing {
        known: other_known,
        column: other_column,
        coefficient: other_coefficient,
    }) = no_q
        .leaf_candidate(&ReadOnly::from(&runtime), &lift, &norm(&lift), &c)
        .unwrap()
    else {
        panic!("one missing proved prime should retain the lift equation")
    };
    assert_eq!(other_known, known);
    assert_eq!(other_column, actual_column);
    assert_eq!(other_coefficient, coefficient);

    // A workspace can register a certified forest prime without adding its
    // logarithm to the direct table. The product filter then contains q=17,
    // but the leaf still has to treat its ideal logarithm as missing.
    runtime.primes[0].push(17);
    runtime.primes[0].sort_unstable();
    runtime.primes[0].dedup();
    let forest_registered = Prepared::new(&runtime, &c).unwrap();
    let Some(LiftLog::OneMissing {
        known: forest_known,
        column: forest_column,
        coefficient: forest_coefficient,
    }) = forest_registered
        .leaf_candidate(&ReadOnly::from(&runtime), &lift, &norm(&lift), &c)
        .unwrap()
    else {
        panic!("a registered prime without a direct log should remain a partial lift")
    };
    assert_eq!(forest_known, known);
    assert_eq!(forest_column, actual_column);
    assert_eq!(forest_coefficient, coefficient);
}
#[test]
fn higher_degree_leaves_match_exact_field_powers_with_both_split_orbits() {
    let runtime = super::super::tests::runtime();
    let c = control();
    let prepared = Prepared::new(&runtime, &c).unwrap();
    let h = (&runtime.group.p * &runtime.group.p - 1u32) / &runtime.group.n;
    let mut non_linear = 0;
    for a in -2..=2 {
        for b in -2..=2 {
            for cc in -2..=2 {
                for d in -2..=2 {
                    let v = [a, b, cc, d].map(BigInt::from);
                    if norm(&v).is_zero() {
                        continue;
                    }
                    if let Some(log) = prepared.leaf(&runtime, &v, &c).unwrap() {
                        assert_eq!(
                            runtime.generator.pow(&(&h * log), &runtime.group.p),
                            image(&v, &runtime.alpha, &runtime.group.p).pow(&h, &runtime.group.p)
                        );
                        non_linear += usize::from(cc != 0 || d != 0);
                    }
                }
            }
        }
    }
    assert!(non_linear >= 8);
    for v in [[-4, 0, 1, 0], [-8, 12, -6, 1]] {
        assert!(prepared
            .leaf(&runtime, &v.map(BigInt::from), &c)
            .unwrap()
            .is_some());
    }
    let stopped = linear::Control::new(
        Instant::now() + Duration::from_secs(10),
        Arc::new(AtomicBool::new(true)),
    );
    assert!(prepared
        .leaf(
            &runtime,
            &[1.into(), 0.into(), 0.into(), 0.into()],
            &stopped
        )
        .is_err());
}
