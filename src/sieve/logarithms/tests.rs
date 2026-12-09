use super::*;
use crate::sieve::{polynomial::Certificate as Polynomial, schirokauer::Evaluator};
fn proof(curve: &str) -> units::Certificate {
    serde_json::from_str(match curve {
        "ss-36" => include_str!("../../../fixtures/sieve-unit-maps-ss-36.json"),
        "ss-52" => include_str!("../../../fixtures/sieve-unit-maps-ss-52.json"),
        _ => unreachable!(),
    })
    .unwrap()
}
#[test]
fn normalization_generators_and_actual_pairing_embeddings_agree_for_all_ss_fields() {
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let polynomial = Polynomial::for_curve(curve).unwrap();
        let group = Supersingular::new(CurveId::from_str(curve).unwrap()).unwrap();
        let value = generator(&polynomial, &group.n).unwrap();
        assert_ne!(value, [String::from("1"), String::from("0")]);
        let mut wrong = group.n.clone();
        wrong += 1u32;
        assert!(generator(&polynomial, &wrong).is_err());
    }
}
#[test]
fn certified_eigenprojections_negate_under_both_number_field_automorphisms() {
    for curve in ["ss-36", "ss-52"] {
        let units = proof(curve).into_anti(None).unwrap();
        let polynomial = units.proof.polynomial();
        let evaluator = Evaluator::new(polynomial).unwrap();
        let fields = polynomial.polynomials().unwrap();
        let order = &units.order;
        let modulus = order * order;
        let m = BigInt::from(modulus.clone());
        let v = residue(&fields[1][2], &modulus).modinv(&modulus).unwrap();
        for (a, b) in [(2, 3), (-4, 5), (7, -9)] {
            let original = [
                evaluator.side_vector(0, &[a.into(), b.into()]).unwrap(),
                evaluator.side_vector(1, &[a.into(), b.into()]).unwrap(),
            ];
            let constant = residue(
                &(BigInt::from(a) - &fields[1][1] * BigInt::from(b) * BigInt::from(v.clone())),
                &modulus,
            );
            let conjugate = [
                evaluator
                    .side_vector(0, &[a.into(), 0.into(), 0.into(), b.into()])
                    .unwrap(),
                evaluator
                    .side_vector(1, &[constant.into(), ((BigInt::from(-b) % &m + &m) % &m)])
                    .unwrap(),
            ];
            let x = units.project(&original).unwrap();
            let y = units.project(&conjugate).unwrap();
            for side in 0..2 {
                assert_eq!((&x[side] + &y[side]) % order, BigUint::zero());
            }
        }
        // Rational integers have zero anti-invariant coordinates.
        let rational = [
            evaluator.side_vector(0, &[7.into()]).unwrap(),
            evaluator.side_vector(1, &[7.into()]).unwrap(),
        ];
        assert_eq!(
            units.project(&rational).unwrap(),
            [BigUint::zero(), BigUint::zero()]
        );
    }
}
#[test]
fn ordinary_ideal_orbits_are_signed_involutions_and_actual_relations_build_a_v2_system() {
    assert!(serde_json::from_str::<Column>(r#"{"kind":"quadratic-unit","unknown":true}"#).is_err());
    for side in 0..2 {
        let base = crate::sieve::factor_base::FactorBase::construct(
            Polynomial::for_curve("ss-36").unwrap(),
            1000,
        )
        .unwrap();
        for (q, r) in base.entries(side) {
            if q == 2 {
                continue;
            }
            let other = if side == 0 {
                power(u64::from(r), 3, u64::from(q))
            } else {
                (u64::from(q) - power(u64::from(r), u64::from(q) - 2, u64::from(q))) % u64::from(q)
            };
            let (a, sign) = orbit(side, u64::from(q), u64::from(r)).unwrap();
            let (b, opposite) = orbit(side, u64::from(q), other).unwrap();
            assert_eq!(a, b);
            assert_eq!(sign, -opposite);
        }
    }
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/sieve-relations-legacy.json"
    ))
    .unwrap();
    let bytes = hex::decode(fixture["journal_hex"].as_str().unwrap()).unwrap();
    let size = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    let frame: serde_json::Value = serde_json::from_slice(&bytes[44..44 + size]).unwrap();
    let source = Snapshot {
        manifest: serde_json::from_value(fixture["manifest"].clone()).unwrap(),
        rows: serde_json::from_value(frame["rows"].clone()).unwrap(),
    };
    source.verify().unwrap();
    let (system, context) = construct(&source, proof("ss-36")).unwrap();
    assert_eq!(system.schema, MODULAR_SYSTEM);
    assert_eq!(system.rows.len(), 1);
    assert!(!context.full_field_logs_certified);
    assert!(construct(&source, proof("ss-52")).is_err());
}
