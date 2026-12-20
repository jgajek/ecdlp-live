use super::*;

fn fixture_randomness() -> [u8; 32] {
    hex::decode("d4d4d8ddd26e605073576945d3d7601fe0fd1030a640502b3d7f777345f6bfe1")
        .unwrap()
        .try_into()
        .unwrap()
}

#[test]
fn new_curve_domains_and_december_17_targets_match_official_details() {
    let overview: serde_json::Value = serde_json::from_str(include_str!(
        "../docs/validation/curve44-2026-12-17/overview-source.json"
    ))
    .unwrap();
    assert_eq!(overview["curves"].as_array().unwrap().len(), 44);
    let beacon = &overview["beacon"];
    let round = beacon["round"].as_u64().unwrap();
    assert_eq!(round, 34887412);
    crate::protocol::verify_beacon(&crate::protocol::Beacon {
        round,
        randomness: beacon["randomnessHex"].as_str().unwrap().into(),
        signature: beacon["signatureHex"].as_str().unwrap().into(),
    })
    .unwrap();
    let randomness: [u8; 32] = hex::decode(beacon["randomnessHex"].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    for (id, source) in [
        (
            CurveId::Ss512Trapdoor,
            include_str!("../docs/validation/curve44-2026-12-17/ss-512-trapdoor.json"),
        ),
        (
            CurveId::Rfc6509,
            include_str!("../docs/validation/curve44-2026-12-17/rfc6509.json"),
        ),
    ] {
        let detail: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(&detail["beacon"], beacon);
        let site_curve = &detail["curve"];
        assert_eq!(site_curve["id"], id.as_str());
        assert_eq!(site_curve["publicKey"]["round"], round);
        let Group::Big(curve) = Group::for_curve(id) else {
            panic!("new challenge must use a Weierstrass group")
        };
        for (name, value) in [
            ("p", &curve.p),
            ("a", &curve.a),
            ("b", &curve.b),
            ("n", &curve.n),
            ("h", &curve.h),
            ("gx", &curve.gx),
            ("gy", &curve.gy),
        ] {
            let site = site_curve["parametersHex"][name].as_str().unwrap();
            assert_eq!(
                BigUint::parse_bytes(site.trim_start_matches("0x").as_bytes(), 16).unwrap(),
                *value,
                "{} {name}",
                id.as_str()
            );
        }
        let public_key = ecdlp_core::derive_public_key(id, round, &randomness).unwrap();
        let compressed = site_curve["publicKey"]["compressedHex"].as_str().unwrap();
        assert_eq!(public_key.compressed_hex, compressed, "{}", id.as_str());
        let group = Group::Big(curve);
        group
            .validate(&group.decode(&hex::decode(compressed).unwrap()).unwrap())
            .unwrap();
    }
}

#[test]
fn fourq_branch_selector_matches_canonical_point_encoding() {
    let group = Group::FourQ;
    let generator = group.generator();
    let mut point = group.identity();
    for _ in 0..64 {
        let key = group.key(&point);
        let expected = u64::from_le_bytes(key[..8].try_into().unwrap())
            ^ u64::from_le_bytes(key[16..24].try_into().unwrap()).rotate_left(31);
        assert_eq!(group.selector(&point), expected);
        point = group.plus(&point, &generator);
    }
}

#[test]
fn all_catalog_groups_validate_generators_live_targets_and_projective_arithmetic() {
    assert_eq!(ALL_CURVES.len(), 44);
    for spec in ALL_CURVES {
        let group = Group::for_curve(spec.id);
        let g = group.generator();
        group.validate(&g).unwrap();
        let a = group.scale(&g, &17u32.into());
        let b = group.scale(&g, &29u32.into());
        assert_eq!(
            group.plus(&a, &b),
            group.scale(&g, &46u32.into()),
            "{}",
            spec.id.as_str()
        );
        assert_eq!(group.decode(&group.key(&a)).unwrap(), a);
        if let (Group::Big(c), Point::Big(q)) = (&group, &a) {
            assert_eq!(
                *q,
                c.scalar_mul_raw(&c.generator(), &17u32.into()),
                "{}",
                spec.id.as_str()
            );
        }
        let pk = ecdlp_core::derive_public_key(spec.id, 34570612, &fixture_randomness()).unwrap();
        let target = group.target(&pk).unwrap();
        assert_eq!(hex::encode(group.key(&target)), pk.compressed_hex);
        let mut rng = SplitMix64::new(42);
        let n = group.order();
        let table: Vec<_> = (0..BRANCHES)
            .map(|_| seed(&group, &target, &n, &mut rng))
            .collect();
        let mut walks: Vec<_> = (0..4)
            .map(|_| seed(&group, &target, &n, &mut rng))
            .collect();
        let constant = vec![table[0].clone(); BRANCHES];
        walks[0] = table[0].clone();
        batch(&group, &target, &n, &constant, &mut walks, &mut rng, None);
        for _ in 0..3 {
            batch(&group, &target, &n, &table, &mut walks, &mut rng, None);
        }
        for w in walks {
            assert_eq!(
                w.q,
                group.plus(&group.scale(&g, &w.a), &group.scale(&target, &w.b)),
                "{} batch invariant",
                spec.id.as_str()
            );
        }
    }
}

#[test]
fn fourq_negation_preserves_full_group_relation_and_reduces_sign() {
    let group = Group::FourQ;
    let p = ecdlp_core::fourq::field_p();
    let n = group.order();
    let target = group.scale(&group.generator(), &987654321u64.into());
    let mut rng = SplitMix64::new(123);
    let table: Vec<_> = (0..BRANCHES)
        .map(|_| seed(&group, &target, &n, &mut rng))
        .collect();
    let mut walks: Vec<_> = (0..8)
        .map(|_| seed_fourq(&group, &target, &n, &p, &mut rng))
        .collect();
    for _ in 0..8 {
        batch(&group, &target, &n, &table, &mut walks, &mut rng, Some(&p));
        for w in &walks {
            assert_eq!(group.key(&w.q)[31] & 0x80, 0);
            assert_eq!(w.selector, group.selector(&w.q));
            assert_eq!(
                w.q,
                group.plus(
                    &group.scale(&group.generator(), &w.a),
                    &group.scale(&target, &w.b)
                )
            );
        }
    }
}

#[test]
fn fourq_point_and_its_negative_share_one_canonical_walk() {
    let group = Group::FourQ;
    let p = ecdlp_core::fourq::field_p();
    let n = group.order();
    let target = group.scale(&group.generator(), &54321u32.into());
    let mut rng = SplitMix64::new(899);
    let mut positive = seed(&group, &target, &n, &mut rng);
    let mut negative = positive.clone();
    let Point::FourQ(((x0, x1), _)) = &mut negative.q else {
        unreachable!()
    };
    if !x0.is_zero() {
        *x0 = &p - &*x0;
    }
    if !x1.is_zero() {
        *x1 = &p - &*x1;
    }
    negative.a = sub(&BigUint::zero(), &negative.a, &n);
    negative.b = sub(&BigUint::zero(), &negative.b, &n);
    canonicalize_fourq(&mut positive, &p, &n);
    canonicalize_fourq(&mut negative, &p, &n);
    assert_eq!(positive.q, negative.q);
    assert_eq!(positive.a, negative.a);
    assert_eq!(positive.b, negative.b);
    assert_eq!(group.key(&positive.q)[31] & 0x80, 0);
}

#[test]
fn fourq_same_branch_correction_keeps_the_original_group_relation() {
    let group = Group::FourQ;
    let p = ecdlp_core::fourq::field_p();
    let n = group.order();
    let generator = group.generator();
    let target = group.scale(&generator, &987654321u64.into());
    let mut rng = SplitMix64::new(234);
    let start = seed_fourq(&group, &target, &n, &p, &mut rng);
    // Adding the identity forces a same-branch candidate, so this test
    // exercises the correction without depending on a random collision.
    let t = Walk {
        q: group.identity(),
        a: BigUint::zero(),
        b: BigUint::zero(),
        steps: 0,
        selector: 0,
    };
    let table = vec![t; BRANCHES];
    let mut walks = vec![start.clone()];
    assert_eq!(
        batch(&group, &target, &n, &table, &mut walks, &mut rng, Some(&p)),
        2
    );
    let w = &walks[0];
    assert_eq!(group.key(&w.q)[31] & 0x80, 0);
    let mut expected = Walk {
        q: group.plus(&start.q, &start.q),
        a: add(&start.a, &start.a, &n),
        b: add(&start.b, &start.b, &n),
        steps: start.steps + 1,
        selector: 0,
    };
    canonicalize_fourq(&mut expected, &p, &n);
    assert_eq!(w.q, expected.q);
    assert_eq!(w.a, expected.a);
    assert_eq!(w.b, expected.b);
    assert_eq!(
        w.q,
        group.plus(&group.scale(&generator, &w.a), &group.scale(&target, &w.b))
    );
}

#[test]
fn fourq_cycle_tracker_detects_short_fruitless_cycle() {
    let group = Group::FourQ;
    let p = ecdlp_core::fourq::field_p();
    let n = group.order();
    let target = group.scale(&group.generator(), &12345u32.into());
    let mut rng = SplitMix64::new(77);
    let a = seed_fourq(&group, &target, &n, &p, &mut rng);
    let b = seed_fourq(&group, &target, &n, &p, &mut rng);
    let mut tracker = CycleTracker::new(a.clone());
    assert!(!tracker.observe(&b));
    assert!(!tracker.observe(&a));
    assert!(tracker.observe(&b));
}

#[test]
fn fourq_negation_checkpoint_is_not_reused_by_plain_generic_rho() {
    let id = CurveId::FourQ;
    let group = Group::FourQ;
    let target = group.scale(&group.generator(), &17u32.into());
    let path = std::env::temp_dir().join(format!(
        "fourq-negation-schema-test-{}.json",
        std::process::id()
    ));
    let shards: Vec<Shard> = (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
    save(
        &path,
        Snapshot {
            schema: FOURQ_NEGATION_VERSION.into(),
            curve: id.as_str().into(),
            target: hex::encode(group.key(&target)),
            seed: 42,
            dp_bits: 6,
            ops: 0,
            compute_ms: 0,
            entries: Vec::new(),
        },
        &shards,
    )
    .unwrap();
    let options = Options {
        threads: 1,
        dp_bits: 6,
        seed: 42,
        seconds: 1,
        max_points: 10,
        checkpoint: Some(&path),
    };
    assert!(load(
        &path,
        id.as_str(),
        &group,
        &target,
        &options,
        &shards,
        CHECKPOINT_VERSION
    )
    .is_err());
    assert_eq!(
        load(
            &path,
            id.as_str(),
            &group,
            &target,
            &options,
            &shards,
            FOURQ_NEGATION_VERSION
        )
        .unwrap(),
        (0, 0, 0)
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn standard_curve_parameters_match_independent_native_implementations() {
    use k256::elliptic_curve::sec1::ToEncodedPoint;
    for (id, bytes) in [
        (
            CurveId::Secp256k1,
            (k256::ProjectivePoint::GENERATOR * k256::Scalar::from(17u64))
                .to_affine()
                .to_encoded_point(true)
                .as_bytes()
                .to_vec(),
        ),
        (
            CurveId::P256,
            (p256::ProjectivePoint::GENERATOR * p256::Scalar::from(17u64))
                .to_affine()
                .to_encoded_point(true)
                .as_bytes()
                .to_vec(),
        ),
        (
            CurveId::P384,
            (p384::ProjectivePoint::GENERATOR * p384::Scalar::from(17u64))
                .to_affine()
                .to_encoded_point(true)
                .as_bytes()
                .to_vec(),
        ),
    ] {
        let group = Group::for_curve(id);
        assert_eq!(
            group.key(&group.scale(&group.generator(), &17u32.into())),
            bytes
        );
    }
    let group = Group::for_curve(CurveId::Bls12381);
    let Point::Big(BigPoint::Affine(x, y)) = group.scale(&group.generator(), &17u32.into()) else {
        panic!()
    };
    let native = bls12_381::G1Affine::from(
        bls12_381::G1Projective::generator() * bls12_381::Scalar::from(17u64),
    )
    .to_uncompressed();
    assert_eq!(x, BigUint::from_bytes_be(&native[..48]));
    assert_eq!(y, BigUint::from_bytes_be(&native[48..]));
}

#[test]
fn added_curve_keys_and_deterministic_signatures_match_independent_python_vectors() {
    let vectors: Vec<serde_json::Value> = [
        include_str!("../fixtures/new-curves.json"),
        include_str!("../fixtures/v416-curves.json"),
        include_str!("../fixtures/v5-curves.json"),
    ]
    .into_iter()
    .flat_map(|fixture| serde_json::from_str::<Vec<serde_json::Value>>(fixture).unwrap())
    .collect();
    for vector in &vectors {
        let id = CurveId::from_str(vector["curve"].as_str().unwrap()).unwrap();
        let group = Group::for_curve(id);
        let scalar =
            BigUint::parse_bytes(vector["scalar"].as_str().unwrap().as_bytes(), 16).unwrap();
        let target = group.scale(&group.generator(), &scalar);
        assert_eq!(
            hex::encode(group.key(&target)),
            vector["public_key_compressed"]
        );
        assert_eq!(group.decode(&group.key(&target)).unwrap(), target);
        let Group::Big(curve) = group else { panic!() };
        let message = vector["message"].as_str().unwrap().as_bytes();
        let (r, s) = curve.sign(&scalar, message).unwrap();
        let signature = [curve.encode_scalar(&r), curve.encode_scalar(&s)].concat();
        assert_eq!(
            hex::encode(signature),
            vector["signature_hex"],
            "{}",
            id.as_str()
        );
        let Point::Big(BigPoint::Affine(x, y)) = target else {
            panic!()
        };
        assert!(curve.verify(&x, &y, message, &r, &s));
        assert!(!curve.verify(&x, &y, b"changed message", &r, &s));
    }
}

#[test]
fn every_group_recovers_a_known_scalar_from_a_nontrivial_collision() {
    for spec in ALL_CURVES {
        let group = Group::for_curve(spec.id);
        let n = group.order();
        let d = BigUint::from(987654321u64);
        let target = group.scale(&group.generator(), &d);
        let a = BigUint::from(13u32);
        let b = BigUint::from(17u32);
        let old_b = BigUint::from(29u32);
        let old_a = sub(&add(&a, &mul(&b, &d, &n), &n), &mul(&old_b, &d, &n), &n);
        assert_eq!(
            group.plus(
                &group.scale(&group.generator(), &a),
                &group.scale(&target, &b)
            ),
            group.plus(
                &group.scale(&group.generator(), &old_a),
                &group.scale(&target, &old_b)
            )
        );
        assert_eq!(
            collision(&group, &target, &n, &a, &b, &(old_a, old_b)),
            Some(d)
        );
        assert_eq!(
            collision(&group, &target, &n, &a, &b, &(a.clone(), b.clone())),
            None
        );
    }
}

#[test]
fn cofactor_torsion_and_noncanonical_points_are_rejected() {
    let ed = Group::Ed;
    let mut order_two = [255u8; 32];
    order_two[0] = 0xec;
    order_two[31] = 0x7f;
    let q = ed.decode(&order_two).unwrap();
    assert!(ed.validate(&q).is_err());
    assert!(ed.validate(&ed.identity()).is_err());
    assert!(ed.decode(&[255; 32]).is_err());
    let bls = Group::for_curve(CurveId::Bls12381);
    assert!(bls
        .validate(&Point::Big(BigPoint::Affine(0u32.into(), 2u32.into())))
        .is_err());
    assert!(bls
        .validate(&Point::Big(BigPoint::Affine(1u32.into(), 2u32.into())))
        .is_err());
}

#[test]
fn ed448_projective_arithmetic_matches_affine_and_rejects_torsion() {
    let group = Group::Ed448;
    let p = ecdlp_core::ed448::field_p();
    let d = &p - 39081u32;
    let g = ecdlp_core::ed448::basepoint();
    for k in [0u32, 1, 2, 17, 29] {
        assert_eq!(
            group.scale(&Point::Ed448(g.clone()), &k.into()),
            Point::Ed448(ecdlp_core::ed448::ed448_scalar_mul(&g, &k.into(), &p, &d))
        );
    }
    assert_eq!(
        group.scale(&group.generator(), &group.order()),
        group.identity()
    );
    assert!(group
        .validate(&Point::Ed448((0u32.into(), &p - 1u32)))
        .is_err());
    assert!(group.validate(&group.identity()).is_err());
    assert!(group.decode(&[255u8; 57]).is_err());
    let fourq = Group::FourQ;
    assert!(fourq.validate(&fourq.identity()).is_err());
    assert!(fourq.decode(&[255u8; 32]).is_err());
}

#[test]
fn new_edwards_groups_sign_for_the_exact_scalar_and_message() {
    for id in [CurveId::Ed448, CurveId::FourQ] {
        let group = Group::for_curve(id);
        let key = group.key(&group.scale(&group.generator(), &17u32.into()));
        let message = ecdlp_core::curves::canonical_message(id, 34570612, "curve_test");
        let signature =
            hex::decode(ecdlp_core::sign_with_scalar(id, 34570612, "curve_test", "11").unwrap())
                .unwrap();
        let check = |msg: &[u8], sig: &[u8]| match id {
            CurveId::Ed448 => {
                ecdlp_core::ed448::verify_strict_ed448(&key, msg, sig).unwrap_or(false)
            }
            CurveId::FourQ => {
                ecdlp_core::fourq::verify_strict_schnorrq(&key, msg, sig).unwrap_or(false)
            }
            _ => unreachable!(),
        };
        assert!(check(message.as_bytes(), &signature));
        assert!(!check(b"changed message", &signature));
        let mut corrupt = signature;
        corrupt[0] ^= 1;
        assert!(!check(message.as_bytes(), &corrupt));
    }
}

#[test]
fn ed448_matches_rfc8032_blank_vector_and_fourq_canonical_generator() {
    // RFC 8032 section 7.4, Blank. Expanded/pruned scalar computed independently
    // from the published seed with Python hashlib.shake_256 (section 5.2.5).
    let scalar = BigUint::from_bytes_le(&hex::decode("e83930a0cea0808ec7ed6667f472a588b411f0545ba4f3ee75025e1d38519cb905c036d81eeed17483f9f56615ceee4fa70501a71fc0bbb700").unwrap());
    let key = hex::decode(concat!(
        "5fd7449b59b461fd2ce787ec616ad46a",
        "1da1342485a70e1f8a0ea75d80e96778",
        "edf124769b46c7061bd6783df1e50f6c",
        "d1fa1abeafe8256180"
    ))
    .unwrap();
    let signature = hex::decode(concat!(
        "533a37f6bbe457251f023c0d88f976ae",
        "2dfb504a843e34d2074fd823d41a591f",
        "2b233f034f628281f2fd7a22ddd47d78",
        "28c59bd0a21bfd3980ff0d2028d4b18a",
        "9df63e006c5d1c2d345b925d8dc00b41",
        "04852db99ac5c7cdda8530a113a0f4db",
        "b61149f05a7363268c71d95808ff2e65",
        "2600"
    ))
    .unwrap();
    let group = Group::Ed448;
    assert_eq!(group.key(&group.scale(&group.generator(), &scalar)), key);
    group.validate(&group.decode(&key).unwrap()).unwrap();
    assert!(ecdlp_core::ed448::verify_strict_ed448(&key, b"", &signature).unwrap());
    assert!(!ecdlp_core::ed448::verify_strict_ed448(&key, b"changed", &signature).unwrap());
    let fourq = Group::FourQ;
    assert_eq!(
        hex::encode(fourq.key(&fourq.generator())),
        "87b2cb2b46a224b95a7820a19bee3f0e5c8b4c8444c3a74942020e63f84a1c6e"
    );
    let p = ecdlp_core::fourq::field_p();
    let torsion = Point::FourQ(((0u32.into(), 0u32.into()), (p - 1u32, 0u32.into())));
    assert!(fourq.validate(&torsion).is_err());
}

#[test]
fn generic_rho_completes_a_real_36_bit_known_answer() {
    let id = CurveId::Ecdlp36;
    let group = Group::for_curve(id);
    let secret = BigUint::from(0x123456789u64);
    let target = group.scale(&group.generator(), &secret);
    let stats = solve(
        id,
        &target,
        Options {
            threads: 2,
            dp_bits: 6,
            seed: 42,
            seconds: 30,
            max_points: 100000,
            checkpoint: None,
        },
    )
    .unwrap();
    assert_eq!(stats.scalar, Some(secret));
    assert_eq!(stats.reason, "solved");
}

#[test]
fn point_limit_checkpoint_resume_and_corruption_detection() {
    let id = CurveId::P256;
    let group = Group::for_curve(id);
    let target = group.scale(&group.generator(), &12345u32.into());
    let path = std::env::temp_dir().join(format!("generic-rho-test-{}.json", std::process::id()));
    let options = |limit| Options {
        threads: 1,
        dp_bits: 1,
        seed: 42,
        seconds: 10,
        max_points: limit,
        checkpoint: Some(path.as_path()),
    };
    let first = solve(id, &target, options(4)).unwrap();
    assert_eq!(first.reason, "point limit");
    assert_eq!(first.dps, 4);
    let second = solve(id, &target, options(8)).unwrap();
    assert_eq!(second.dps, 8);
    assert!(second.ops >= first.ops);
    assert!(second.compute_ms >= first.compute_ms);
    let wrong = group.scale(&group.generator(), &12346u32.into());
    assert!(solve(id, &wrong, options(8)).is_err());
    let mut envelope: Envelope = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    envelope.snapshot.ops += 1;
    fs::write(&path, serde_json::to_vec(&envelope).unwrap()).unwrap();
    assert!(solve(id, &target, options(8)).is_err());
    fs::remove_file(path).unwrap();
}
