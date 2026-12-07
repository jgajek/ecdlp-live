use super::*;
use ecdlp_core::rho::SplitMix64;

fn reference_evaluate(poly: &[BigInt], x: u32, p: u32) -> u32 {
    let value: BigInt = poly
        .iter()
        .enumerate()
        .map(|(i, a)| a * BigInt::from(x).pow(i as u32))
        .sum();
    ((value % p + BigInt::from(p)) % p).to_u32().unwrap()
}
#[test]
fn modular_square_roots_match_exhaustive_tables_and_large_two_adic_orders() {
    for prime in primes(509).unwrap() {
        let mut table = vec![false; prime as usize];
        for x in 0..prime {
            table[(u64::from(x) * u64::from(x) % u64::from(prime)) as usize] = true;
        }
        for a in 0..prime {
            let root = square_root(u64::from(a), u64::from(prime)).unwrap();
            assert_eq!(root.is_some(), table[a as usize]);
            if let Some(root) = root {
                assert_eq!(root * root % u64::from(prime), u64::from(a));
            }
        }
    }
    let mut rng = SplitMix64::new(442);
    for p in [65537u64, 786433, 999983] {
        for _ in 0..1000 {
            let x = rng.next_u64() % p;
            let a = x * x % p;
            let root = square_root(a, p).unwrap().unwrap();
            assert_eq!(root * root % p, a);
        }
    }
    let all = primes(MAX_BOUND).unwrap();
    assert_eq!(all.len(), 78498);
    assert_eq!(all.last(), Some(&999983));
    assert!(primes(1).is_err());
    assert!(primes(MAX_BOUND + 1).is_err());
}

#[test]
fn every_ordinary_root_and_exception_matches_brute_force_on_all_ss_fields() {
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let polynomial = Polynomial::for_curve(curve).unwrap();
        let fields = polynomial.polynomials().unwrap();
        let base = FactorBase::construct(polynomial, 257).unwrap();
        base.verify().unwrap();
        for (side, poly) in fields.iter().enumerate() {
            let disc = if side == 0 {
                BigInt::from(256)
            } else {
                &poly[1] * &poly[1] - 4 * &poly[0] * &poly[2]
            };
            for prime in primes(257).unwrap() {
                let lead_zero = (poly.last().unwrap() % prime).is_zero();
                let disc_zero = (&disc % prime).is_zero();
                let roots = base.sides[side].ordinary.iter().find(|r| r.prime == prime);
                let exception = base.sides[side]
                    .exceptional
                    .iter()
                    .find(|r| r.prime == prime);
                if lead_zero || disc_zero {
                    assert!(roots.is_none());
                    let exception = exception.unwrap();
                    assert_eq!(exception.divides_leading_coefficient, lead_zero);
                    assert_eq!(exception.divides_discriminant, disc_zero);
                } else {
                    assert!(exception.is_none());
                    let expected: Vec<_> = (0..prime)
                        .filter(|&x| reference_evaluate(poly, x, prime) == 0)
                        .collect();
                    assert_eq!(roots.map(|r| r.roots.clone()).unwrap_or_default(), expected);
                }
            }
        }
    }
}

#[test]
fn discriminants_and_nonmonic_exceptions_are_not_ordinary_roots() {
    let poly: Vec<BigInt> = vec![1.into(), 1.into(), 5.into()];
    let disc = discriminant(&poly).unwrap();
    assert_eq!(disc, BigInt::from(-19));
    assert_eq!(
        classify(&poly, &disc, 5),
        Exceptional {
            prime: 5,
            divides_leading_coefficient: true,
            divides_discriminant: false
        }
    );
    assert_eq!(
        classify(&poly, &disc, 19),
        Exceptional {
            prime: 19,
            divides_leading_coefficient: false,
            divides_discriminant: true
        }
    );
    let poly: Vec<BigInt> = vec![1.into(), 0.into(), 3.into()];
    assert_eq!(
        classify(&poly, &discriminant(&poly).unwrap(), 3),
        Exceptional {
            prime: 3,
            divides_leading_coefficient: true,
            divides_discriminant: true
        }
    );
    let mut base = FactorBase::construct(Polynomial::for_curve("ss-36").unwrap(), 257).unwrap();
    // g modulo 3 degenerates to a linear polynomial with root zero. It is not
    // accepted by this ordinary-root path without its nonmonic contribution.
    base.sides[1].exceptional.retain(|r| r.prime != 3);
    base.sides[1].ordinary.push(Roots {
        prime: 3,
        roots: vec![0],
    });
    base.sides[1].ordinary.sort_unstable_by_key(|r| r.prime);
    assert!(base.verify().is_err());
}

#[test]
fn incomplete_duplicate_composite_badly_bound_and_forged_bases_are_rejected() {
    let base = FactorBase::construct(Polynomial::for_curve("ss-128").unwrap(), 257).unwrap();
    let mut changed = base.clone();
    changed.sides[0].ordinary[0].roots.pop();
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.sides[0].ordinary[0].roots[0] += 1;
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    let duplicate = changed.sides[0].ordinary[0].clone();
    changed.sides[0].ordinary.insert(0, duplicate);
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.sides[0].ordinary[0].prime = 15;
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.sides.swap(0, 1);
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.sides[0].exceptional.clear();
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.sides[0].exceptional[0].divides_leading_coefficient = true;
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.bound = 2;
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.bound = MAX_BOUND + 1;
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.polynomial_sha256 = "00".repeat(32);
    assert!(changed.verify().is_err());
    let mut changed = base.clone();
    changed.coverage = "complete-maximal-order".into();
    assert!(changed.verify().is_err());
    let value = serde_json::to_value(&base).unwrap();
    let mut changed = value.clone();
    changed["polynomial"]["g"][1] = serde_json::json!("0");
    let changed: FactorBase = serde_json::from_value(changed).unwrap();
    assert!(changed.verify().is_err());
    let mut changed = value;
    changed["unexpected"] = serde_json::json!(true);
    assert!(serde_json::from_value::<FactorBase>(changed).is_err());
}
