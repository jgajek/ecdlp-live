use super::*;
use num_traits::ToPrimitive;

fn multiply(a: &[BigUint; 2], b: &[BigUint; 2], selected: &Selected) -> [BigUint; 2] {
    let p = &selected.p;
    let product = &a[1] * &b[1] % p;
    [
        residue(
            &(BigInt::from(&a[0] * &b[0])
                - BigInt::from(selected.c) * BigInt::from(product.clone())),
            p,
        ),
        (&a[0] * &b[1] + &a[1] * &b[0] + p - &selected.s * product % p) % p,
    ]
}
fn pow(mut a: [BigUint; 2], mut n: BigUint, selected: &Selected) -> [BigUint; 2] {
    let mut out = [BigUint::one(), BigUint::zero()];
    while !n.is_zero() {
        if n.bit(0) {
            out = multiply(&out, &a, selected);
        }
        a = multiply(&a, &a, selected);
        n >>= 1usize;
    }
    out
}

#[test]
fn all_supersingular_polynomials_bridge_real_pairing_images_and_preserve_the_dlp() {
    for id in [
        CurveId::Ss36,
        CurveId::Ss52,
        CurveId::Ss68,
        CurveId::Ss128,
        CurveId::Ss192,
        CurveId::Ss224,
        CurveId::Ss256,
        CurveId::Ss320,
        CurveId::Ss384,
        CurveId::Ss512,
    ] {
        let pairing = Supersingular::new(id).unwrap();
        let cert = construct(id.as_str(), &pairing.p, &pairing.n).unwrap();
        let selected = cert.verify().unwrap();
        let group = crate::general::Group::for_curve(id);
        let generator = group.generator();
        let base = pairing.apply(&generator).unwrap().unwrap();
        let encoded = selected.encode(&base).unwrap();
        assert_ne!(encoded, [BigUint::one(), BigUint::zero()]);
        assert_eq!(
            pow(encoded.clone(), pairing.n.clone(), &selected),
            [BigUint::one(), BigUint::zero()]
        );
        for k in [2u64, 37, 1234567] {
            let image = pairing
                .apply(&group.scale(&generator, &BigUint::from(k)))
                .unwrap()
                .unwrap();
            let output = selected.encode(&image).unwrap();
            assert_eq!(output, pow(encoded.clone(), BigUint::from(k), &selected));
            assert_eq!(selected.decode(&output).unwrap(), image);
        }
        assert!(selected
            .encode(&Fp2 {
                re: pairing.p.clone(),
                im: BigUint::zero()
            })
            .is_err());
        assert!(selected
            .decode(&[pairing.p.clone(), BigUint::zero()])
            .is_err());
    }
}

#[test]
fn small_prime_certificates_and_exhaustive_field_values_have_the_same_arithmetic() {
    for prime in [
        3u32, 7, 11, 19, 23, 31, 43, 47, 59, 67, 71, 79, 83, 103, 107, 127,
    ] {
        let p = BigUint::from(prime);
        let certificate = construct("ss-36", &p, &BigUint::one()).unwrap();
        let selected = certificate.check(&p, &BigUint::one()).unwrap();
        let bound = if prime <= 23 { prime } else { 8 };
        for a in 0..bound {
            for b in 0..bound {
                let value = Fp2 {
                    re: BigUint::from(a),
                    im: BigUint::from(b),
                };
                let encoded = selected.encode(&value).unwrap();
                assert_eq!(selected.decode(&encoded).unwrap(), value);
                for (c, d) in [(0u32, 0u32), (1, 0), (0, 1), (2, 2)] {
                    let other = Fp2 {
                        re: BigUint::from(c) % &p,
                        im: BigUint::from(d) % &p,
                    };
                    assert_eq!(
                        selected.encode(&value.multiply(&other, &p)).unwrap(),
                        multiply(&encoded, &selected.encode(&other).unwrap(), &selected)
                    );
                }
            }
        }
        let a = integer(&certificate.lattice_basis[0][0]).unwrap();
        let b = integer(&certificate.lattice_basis[0][1]).unwrap();
        let norm = (&a * &a + &b * &b).to_i64().unwrap();
        let radius = BigUint::from(norm as u64).sqrt().to_i64().unwrap() + 1;
        let s = selected.s.to_i64().unwrap();
        // Brute-force the lattice ball independently of Gauss reduction.
        for u in -radius..=radius {
            for v in -radius..=radius {
                if (u != 0 || v != 0) && (u - s * v).rem_euclid(i64::from(prime)) == 0 {
                    assert!(u * u + v * v >= norm);
                }
            }
        }
    }
}

#[test]
fn gauss_half_integer_ties_terminate_and_sylvester_resultants_are_exact() {
    let basis = gauss(&BigUint::from(2u32), &BigUint::one()).unwrap();
    assert_eq!(norm(&basis[0]), BigInt::from(2));
    for p in 2u32..60 {
        for s in 1..p {
            let basis = gauss(&BigUint::from(p), &BigUint::from(s)).unwrap();
            assert_eq!(
                (&basis[0][0] * &basis[1][1] - &basis[0][1] * &basis[1][0]).abs(),
                BigInt::from(p)
            );
            assert!(2 * dot(&basis[0], &basis[1]).abs() <= norm(&basis[0]));
            assert!(norm(&basis[0]) <= norm(&basis[1]));
        }
    }
    assert_eq!(
        resultant(&[1.into(), 0.into(), 1.into()], &[(-2).into(), 1.into()]).unwrap(),
        BigInt::from(5)
    );
    assert_eq!(
        resultant(&[(-1).into(), 0.into(), 1.into()], &[(-1).into(), 1.into()]).unwrap(),
        BigInt::zero()
    );
}

#[test]
fn polynomial_certificates_reject_every_changed_invariant_and_noncanonical_input() {
    let pairing = Supersingular::new(CurveId::Ss128).unwrap();
    let certificate = construct("ss-128", &pairing.p, &pairing.n).unwrap();
    let original = serde_json::to_value(&certificate).unwrap();
    let mutations = [
        ("/schema", serde_json::json!("future")),
        ("/method", serde_json::json!("unverified")),
        ("/curve", serde_json::json!("ss-52")),
        ("/characteristic", serde_json::json!("3")),
        ("/subgroup_order", serde_json::json!("1")),
        ("/quadratic_constant", serde_json::json!(1)),
        ("/sqrt_2c", serde_json::json!("0")),
        ("/f/0", serde_json::json!("2")),
        ("/g/1", serde_json::json!("0")),
        ("/common_factor/1", serde_json::json!("1")),
        ("/lattice_basis/0/1", serde_json::json!("0")),
        ("/lattice_basis/1/0", serde_json::json!("0")),
        ("/root_in_pairing_field/1", serde_json::json!("0")),
        ("/resultant", serde_json::json!("1")),
        ("/g/0", serde_json::json!("-0")),
        ("/g/0", serde_json::json!("00")),
    ];
    for (pointer, value) in mutations {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let parsed: Certificate = serde_json::from_value(changed).unwrap();
        assert!(parsed.verify().is_err(), "{pointer}");
    }
    assert!(integer(&format!("1{}", "0".repeat(100))).is_err());
    assert!(integer("+1").is_err());
    assert!(integer(" 1").is_err());
    assert!(construct("test", &BigUint::from(13u32), &BigUint::one()).is_err());
}
