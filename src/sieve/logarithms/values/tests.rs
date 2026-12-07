use super::*;

#[test]
fn field_unit_images_replay_the_global_witness_modulo_p_for_both_norm_signs() {
    let expected = [
        ("ss-36", ["200b1f8b0", "4bcbe4747"]),
        ("ss-52", ["12d9605bab3d4b", "21d3fe0269d99f"]),
    ];
    for (curve, known) in expected {
        let text = match curve {
            "ss-36" => include_str!("../../../../fixtures/sieve-unit-maps-ss-36.json"),
            _ => include_str!("../../../../fixtures/sieve-unit-maps-ss-52.json"),
        };
        let proof: units::Certificate = serde_json::from_str(text).unwrap();
        let image = proof.quadratic_field_image().unwrap();
        let group = Supersingular::new(CurveId::from_str(curve).unwrap()).unwrap();
        let norm = (&image.re * &image.re + &image.im * &image.im) % &group.p;
        assert_eq!(
            norm,
            if curve == "ss-36" {
                BigUint::one()
            } else {
                &group.p - 1u32
            }
        );
        assert_eq!(
            [image.re.to_str_radix(16), image.im.to_str_radix(16)],
            known
        );
    }
}

#[test]
fn scalar_assembly_requires_both_unique_residuals_and_the_correct_actual_unit_log() {
    // Isolated assembly test, not a replacement for source-relation validation.
    // This coordinate is independently checked by exponentiation of the actual
    // compact global unit, even when a toy affine system has a unique answer.
    let proof: units::Certificate = serde_json::from_str(include_str!(
        "../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let order = crate::general::Group::for_curve(CurveId::Ss36).order();
    let correct = BigUint::parse_bytes(b"9337cc165", 16).unwrap();
    for offset in [0u32, 1] {
        let value = (&correct + offset).to_str_radix(16);
        let system = System {
            schema: crate::sieve::SYSTEM.into(),
            curve: "ss-36".into(),
            columns: 1,
            rows: vec![vec![(0, Coefficient::Signed(1))]],
            rhs: Some(vec![value.clone()]),
        };
        let context = Context {
            schema: super::super::SCHEMA.into(),
            method: super::super::METHOD.into(),
            source_sha256: "0".repeat(64),
            system_sha256: system.digest().unwrap(),
            unit_maps: proof.clone().into(),
            field_generator: generator(proof.polynomial(), &order).unwrap(),
            columns: vec![Column::QuadraticUnit {}],
            source_rows: 1,
            zero_rows: 0,
            duplicate_rows: 0,
            full_field_logs_certified: false,
            aggregation: None,
        };
        let solution = Solution {
            schema: crate::sieve::CERTIFICATE.into(),
            system_sha256: system.digest().unwrap(),
            curve: "ss-36".into(),
            mode: Mode::Solve,
            vector: vec![value],
            attempts: 0,
            matrix_applications: 0,
            elapsed_ms: 0,
        };
        let mut control = linear::Control::new(
            Instant::now() + Duration::from_secs(60),
            Arc::new(AtomicBool::new(false)),
        );
        let rank = rank::build::<1>(&system, &order, false, 8, 42, &mut control).unwrap();
        let result = assemble(&system, &context, &solution, &rank, &mut control);
        if offset == 0 {
            let result = result.unwrap();
            assert!(result.factor_base_logs_certified);
            assert_eq!(result.quadratic_unit_log, "9337cc165");
        } else {
            assert!(result
                .err()
                .unwrap()
                .to_string()
                .contains("actual finite-field image"));
        }
    }
}
