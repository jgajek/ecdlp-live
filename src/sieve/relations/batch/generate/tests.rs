use super::*;

#[test]
fn candidate_filter_precedes_the_job_cap_and_propagates_errors() {
    let template = crate::sieve::relations::tests::job("ss-128", 1000);
    let all = select(&template, 1, 3, 1000, 16, false).unwrap();
    let mut visited = 0;
    let selected = select_where(&template, 1, 3, 1000, 3, false, |_| {
        visited += 1;
        Ok(visited > 2)
    })
    .unwrap();
    assert_eq!(visited, 5);
    assert_eq!(
        serde_json::to_value(&selected).unwrap(),
        serde_json::to_value(&all[2..5]).unwrap()
    );
    assert!(select_where(&template, 1, 3, 1000, 3, false, |_| Err(
        "selection failed".into()
    ))
    .is_err());
}

#[test]
fn word_primality_matches_trial_division_and_wide_big_integer_reference() {
    for n in 0u64..20000 {
        let trial = n >= 2
            && !(2..)
                .take_while(|d| d * d <= n)
                .any(|d| n.is_multiple_of(d));
        assert_eq!(prime(n), trial, "{n}");
    }
    for n in [
        1000000007,
        34359738467,
        999999999989,
        341550071728321,
        3825123056546413051,
        18446744073709551557,
        u64::MAX,
    ] {
        assert_eq!(
            prime(n),
            cofactor::prime64_reference(&BigUint::from(n)),
            "{n}"
        );
    }
}
#[test]
fn square_roots_match_exhaustive_small_fields_and_wide_squaring() {
    for p in (3..257).filter(|&p| prime(p)) {
        for a in 0..p {
            let expected = (0..p).find(|&r| r * r % p == a);
            assert_eq!(square_root(a, p).unwrap(), expected, "{p} {a}");
        }
    }
    for p in [
        65537,
        998244353,
        2013265921,
        206158430209,
        1000000007,
        34359738467,
        999999999989,
    ] {
        assert!(cofactor::prime64_reference(&p.into()));
        assert_eq!(multiply(p - 1, p - 1, p), 1);
        for a in [1, 2, 17, p - 2, p - 1] {
            let square = (BigUint::from(a).pow(2) % p).to_u64().unwrap();
            assert_eq!(square_root(square, p).unwrap(), Some(a.min(p - a)));
        }
    }
}
#[test]
fn all_five_ss_root_sets_match_catalogs_and_independent_wide_root_counts() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        let poly = polynomial::Certificate::for_curve(curve).unwrap();
        let fields = poly.polynomials().unwrap();
        let base = FactorBase::construct(poly, 1000).unwrap();
        for (side, field) in fields.iter().enumerate() {
            let found = (3..=1000)
                .filter(|&p| prime(p))
                .flat_map(|p| {
                    roots(field, side, p)
                        .unwrap()
                        .into_iter()
                        .map(move |r| (p, r))
                })
                .collect::<Vec<_>>();
            let expected = base
                .entries(side)
                .into_iter()
                .filter(|&(p, _)| p >= 3)
                .map(|(p, r)| (u64::from(p), u64::from(r)))
                .collect::<Vec<_>>();
            assert_eq!(found, expected, "{curve} {side}");
            for p in [1000000007u64, 1000000009, 34359738467, 999999999989] {
                assert!(cofactor::prime64_reference(&p.into()));
                let out = roots(field, side, p).unwrap();
                let modulus = BigInt::from(p);
                let rem = |v: BigInt| ((v % &modulus + &modulus) % &modulus).to_biguint().unwrap();
                let expected = if side == 0 {
                    if p % 8 == 1 {
                        4
                    } else {
                        0
                    }
                } else {
                    let d = rem(&field[1] * &field[1] - BigInt::from(4) * &field[0] * &field[2]);
                    if !rem(field[2].clone()).is_zero()
                        && !d.is_zero()
                        && d.modpow(&BigUint::from((p - 1) / 2), &p.into()).is_one()
                    {
                        2
                    } else {
                        0
                    }
                };
                assert_eq!(out.len(), expected, "{curve} {side} {p}");
                for r in out {
                    let value = field.iter().enumerate().fold(BigInt::zero(), |a, (i, c)| {
                        a + c * BigInt::from(r).pow(i as u32)
                    });
                    assert!(rem(value).is_zero());
                }
            }
        }
    }
}
#[test]
fn bounded_selection_matches_catalog_order_and_refuses_invalid_intervals() {
    let mut template = crate::sieve::relations::tests::job("ss-128", 1000);
    for side in 0..2 {
        let selected = select(&template, side, 3, 1000, 7, false).unwrap();
        let expected = template
            .factor_base
            .entries(side)
            .into_iter()
            .filter(|&(q, _)| q >= 3)
            .take(7)
            .map(|(q, r)| (u64::from(q), u64::from(r)))
            .collect::<Vec<_>>();
        assert_eq!(
            selected
                .iter()
                .map(|p| (p.prime, p.root))
                .collect::<Vec<_>>(),
            expected
        );
    }
    for (side, lo, hi, limit) in [
        (2, 3, 100, 1),
        (0, 3, 1000003, 1),
        (0, 3, MAX_Q + 1, 1),
        (0, 10, 9, 1),
        (0, 3, 100, 0),
        (0, 3, 100, 4097),
        (0, 1001, 2000, 1),
    ] {
        assert!(select(&template, side, lo, hi, limit, false).is_err());
    }
    template.large_primes = Some(LargePrimePlan {
        bound: MAX_Q,
        max_per_side: 2,
        cofactor_work: 10000,
    });
    template.method = LARGE_METHOD.into();
    template.radius = 1;
    template.b_max = 1;
    let selected = select(&template, 1, 34359738467, 34359738467, 2, false).unwrap();
    assert_eq!(selected.len(), 2);
    let plan = Plan {
        row_bands: None,
        q_b_max: None,
        physical_bound: None,
        share_base: false,
        schema: super::super::SCHEMA.into(),
        template,
        ideals: selected,
    };
    plan.verify().unwrap();
}
