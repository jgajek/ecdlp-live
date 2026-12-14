use super::*;

// Plain BigUint convolution and polynomial division, independent of Montgomery
// representation, fixed arrays, specialized squaring and coefficient shortcuts.
fn reference_multiply(
    a: &[BigUint],
    b: &[BigUint],
    poly: &[BigInt],
    modulus: &BigUint,
) -> Vec<BigUint> {
    let degree = poly.len() - 1;
    let leading = residue(&poly[degree], modulus).modinv(modulus).unwrap();
    let mut out = vec![BigUint::zero(); (a.len() + b.len() - 1).max(degree)];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] = (&out[i + j] + x * y) % modulus;
        }
    }
    for k in (degree..out.len()).rev() {
        let scale = &out[k] * &leading % modulus;
        for (i, coefficient) in poly.iter().take(degree).enumerate() {
            let value = &scale * residue(coefficient, modulus) % modulus;
            out[k - degree + i] = (&out[k - degree + i] + modulus - value) % modulus;
        }
    }
    out.truncate(degree);
    out
}
fn reference_map(
    input: &[BigInt],
    poly: &[BigInt],
    order: &BigUint,
    exponent: &BigUint,
) -> Option<Vec<BigUint>> {
    let modulus = order * order;
    let mut out = vec![BigUint::zero(); poly.len() - 1];
    out[0] = BigUint::one();
    let base: Vec<_> = input.iter().map(|x| residue(x, &modulus)).collect();
    for bit in (0..exponent.bits()).rev() {
        out = reference_multiply(&out, &out, poly, &modulus);
        if exponent.bit(bit) {
            out = reference_multiply(&out, &base, poly, &modulus);
        }
    }
    out[0] = (&out[0] + &modulus - 1u32) % &modulus;
    if out.iter().any(|x| x % order != BigUint::zero()) {
        return None;
    }
    Some(out.into_iter().map(|x| x / order).collect())
}

fn check<const L: usize>(curve: &str) {
    let polynomial = Polynomial::for_curve(curve).unwrap();
    let context = Context::<L>::new(Plan::new(&polynomial).unwrap()).unwrap();
    let inputs: Vec<Vec<BigInt>> = vec![
        vec![1.into()],
        vec![1.into(), (-2).into()],
        vec![(-17).into(), 3.into()],
        vec![7.into(), 0.into(), (-2).into(), 5.into()],
        vec![
            1.into(),
            0.into(),
            0.into(),
            0.into(),
            0.into(),
            0.into(),
            1.into(),
        ],
    ];
    for input in inputs {
        let answer = context.evaluate(&input).unwrap();
        for (side, result) in answer.iter().enumerate() {
            let expected = reference_map(
                &input,
                &context.plan.polynomials[side],
                &context.plan.order,
                &context.plan.exponents[side],
            )
            .unwrap();
            assert_eq!(
                result.full_vector,
                expected
                    .iter()
                    .map(|x| x.to_str_radix(16))
                    .collect::<Vec<_>>()
            );
            assert!(context.plan.class_bounds[side] < context.plan.order);
        }
    }
    let a = vec![1.into(), (-2).into()];
    let b = vec![(-17).into(), 3.into()];
    let product = vec![(-17).into(), 37.into(), (-6).into()];
    let aa = context.evaluate(&a).unwrap();
    let bb = context.evaluate(&b).unwrap();
    let cc = context.evaluate(&product).unwrap();
    for side in 0..2 {
        for i in 0..cc[side].full_vector.len() {
            let x = BigUint::parse_bytes(aa[side].full_vector[i].as_bytes(), 16).unwrap();
            let y = BigUint::parse_bytes(bb[side].full_vector[i].as_bytes(), 16).unwrap();
            assert_eq!(
                (&x + &y) % &context.plan.order,
                BigUint::parse_bytes(cc[side].full_vector[i].as_bytes(), 16).unwrap()
            );
        }
    }
    // The explicit cyclotomic unit 1+X-X³ has norm one and a nonzero full map
    // at each published modulus. This witnesses rank one on the f-side only.
    let unit = vec![1.into(), 1.into(), 0.into(), (-1).into()];
    assert_eq!(
        polynomial::resultant(&context.plan.polynomials[0], &unit).unwrap(),
        BigInt::one()
    );
    let mapped = context.rings[0]
        .map(&unit, &context.plan.exponents[0], &context.plan.order)
        .unwrap();
    assert!(mapped.iter().any(|x| !x.is_zero()));
    assert!(context.evaluate(&[BigInt::zero()]).is_err());
    assert!(context
        .evaluate(&[BigInt::from(context.plan.order.clone())])
        .is_err());
}
#[test]
fn all_ss_maps_match_independent_arithmetic_additivity_and_a_real_unit_witness() {
    check::<2>("ss-36");
    check::<2>("ss-52");
    check::<2>("ss-68");
    check::<4>("ss-128");
    check::<6>("ss-192");
    check::<7>("ss-224");
    check::<8>("ss-256");
    check::<10>("ss-320");
    check::<12>("ss-384");
    check::<16>("ss-512");
}

#[test]
fn exhaustive_small_quotient_units_reject_zero_divisors_and_kill_ellth_powers() {
    let order = BigUint::from(3u32);
    let modulus = BigUint::from(9u32);
    let f = vec![1.into(), 0.into(), 0.into(), 0.into(), 1.into()];
    let ring = Ring::<1>::new(&f, &modulus).unwrap();
    let exponent = BigUint::from(8u32);
    let mut units = 0;
    for mut code in 0..81 {
        let mut input = Vec::new();
        for _ in 0..4 {
            input.push(BigInt::from(code % 3));
            code /= 3;
        }
        let expected = reference_map(&input, &f, &order, &exponent);
        let result = ring.map(&input, &exponent, &order);
        assert_eq!(result.is_ok(), expected.is_some());
        if let Some(expected) = expected {
            units += 1;
            assert_eq!(result.unwrap(), expected);
            let element = ring.encode(&input).unwrap();
            let cube = ring.power(&element, &order);
            let representative: Vec<_> = cube
                .iter()
                .map(|&x| BigInt::from(ring.scalar.decode(x)))
                .collect();
            assert!(ring
                .map(&representative, &exponent, &order)
                .unwrap()
                .iter()
                .all(Zero::is_zero));
        }
    }
    assert_eq!(units, 64);
    assert!(ring
        .map(&[(-1).into(), 1.into(), 1.into()], &exponent, &order)
        .is_err());
    assert!(ring.encode(&[]).is_err());
    assert!(ring.encode(&vec![1.into(); 8]).is_err());
    assert!(Ring::<1>::new(&[1.into(), 1.into(), 3.into()], &modulus).is_err());
}

#[test]
fn certificates_recompute_the_exact_vectors_and_reject_every_bound_or_identity_change() {
    let polynomial = Polynomial::for_curve("ss-128").unwrap();
    let coefficients = vec!["1".into(), "-2".into()];
    let input = vec![1.into(), (-2).into()];
    let certificate = Certificate {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        polynomial_sha256: polynomial.digest().unwrap(),
        sides: calculate(&polynomial, &input).unwrap(),
        polynomial,
        coefficients,
    };
    certificate.verify().unwrap();
    let original = serde_json::to_value(&certificate).unwrap();
    for (pointer, value) in [
        ("/schema", serde_json::json!("future")),
        ("/method", serde_json::json!("future")),
        ("/polynomial_sha256", serde_json::json!("00")),
        ("/coefficients/0", serde_json::json!("00")),
        ("/sides/0/full_vector/0", serde_json::json!("00")),
        ("/sides/0/exponent", serde_json::json!("1")),
        ("/sides/1/residue_degree", serde_json::json!(0)),
        ("/sides/1/unit_rank", serde_json::json!(0)),
        ("/sides/0/class_number_upper_bound", serde_json::json!("1")),
    ] {
        let mut value_changed = original.clone();
        *value_changed.pointer_mut(pointer).unwrap() = value;
        let changed: Certificate = serde_json::from_value(value_changed).unwrap();
        assert!(changed.verify().is_err(), "{pointer}");
    }
}
