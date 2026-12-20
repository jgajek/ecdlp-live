use super::*;
use sha2::{Digest, Sha256};

#[test]
fn ss68_auto_route_preserves_existing_checkpoint_engines() {
    let directory = std::env::temp_dir().join(format!(
        "ss68-auto-route-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let native = directory.join("native.json");
    let mov = directory.join("mov.json");
    assert!(ss68_auto_mov(None, &native, &mov).unwrap());
    std::fs::write(
        &native,
        r#"{"snapshot":{"representation":"weierstrass","entries":[]},"sha256":"test"}"#,
    )
    .unwrap();
    assert!(!ss68_auto_mov(None, &native, &mov).unwrap());
    std::fs::write(
        &mov,
        r#"{"snapshot":{"representation":"tate-fp2","entries":[]},"sha256":"test"}"#,
    )
    .unwrap();
    assert!(ss68_auto_mov(None, &native, &mov).is_err());
    assert!(ss68_auto_mov(Some(&mov), &native, &mov).unwrap());
    assert!(!ss68_auto_mov(Some(&native), &native, &mov).unwrap());
    std::fs::write(&mov, r#"{"snapshot":{"representation":"unknown"}}"#).unwrap();
    assert!(ss68_auto_mov(Some(&mov), &native, &mov).is_err());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn field_log_worker_budgets_are_explicit_and_preserve_the_single_core_default() {
    assert_eq!(solve_cpu_threads(None, true).unwrap(), 1);
    assert_eq!(solve_cpu_threads(Some(3), true).unwrap(), 3);
    assert_eq!(solve_cpu_threads(Some(256), true).unwrap(), 256);
    assert!(solve_cpu_threads(Some(257), true).is_err());
    assert!(solve_cpu_threads(Some(0), true).is_err());
    assert_eq!(solve_cpu_threads(Some(1024), false).unwrap(), 1024);
    assert_eq!(solve_cpu_threads(Some(3), false).unwrap(), 3);
}

pub(super) fn fixture() -> Proof {
    // Published server proof #6, also tested by the project's native CLI.
    let beacon = Beacon {
        round: 34570612,
        randomness: "d4d4d8ddd26e605073576945d3d7601fe0fd1030a640502b3d7f777345f6bfe1".into(),
        signature: "908edda06c0ee0a639fd786e5d21e633c3aa2d3455e3b88dd3b502441f26084da742574032a7c468cd4f2cc4ab3b58c1".into(),
    };
    let pk = derive_public_key(
        CurveId::Ecdlp36,
        beacon.round,
        &randomness_bytes(&beacon.randomness).unwrap(),
    )
    .unwrap();
    Proof {
        schema: SCHEMA.into(),
        curve_id: "ecdlp-36".into(),
        handle: "grittygrease".into(),
        public_key_compressed: pk.compressed_hex,
        message: canonical_message(CurveId::Ecdlp36, beacon.round, "grittygrease"),
        signature_hex: "0077cdcfdb075d224f2d".into(),
        beacon,
        compute_ms: 0,
        total_ops: 0,
        threads: 1,
        engine_revision: ENGINE_REVISION.into(),
    }
}

#[test]
fn char3_published_proof_verifies_every_binding() {
    // Site proof #3641 and its signed December 19 beacon.
    let proof = Proof {
        schema: SCHEMA.into(),
        curve_id: "char3-97".into(),
        handle: "grittygrease".into(),
        beacon: Beacon {
            round: 34945012,
            randomness:
                "cd2699b6572d689ed3abc7a93e95479da23c9d4de51a3ad272fb80af4b237d56"
                    .into(),
            signature: "96a8ceb4c27178d146d62c527ad4f4ca1ac0d14c398fe071b1ccada4aa57ce39b7533dd75998d7d16632e6da5ee15dd7".into(),
        },
        public_key_compressed: "030273f6cc61ec1f7d57e31acd3f4d98b6b1a7de6b".into(),
        message: "ecdlp.live|v1|char3-97|34945012|grittygrease".into(),
        signature_hex:
            "079e4883606318dfb53ab55ad05a8c12dda0d90d65e1d7291574dca64ba34c8c80de611a8a17"
                .into(),
        compute_ms: 0,
        total_ops: 0,
        threads: 1,
        engine_revision: "site-proof-3641".into(),
    };
    verify(&proof).unwrap();
    let mut wrong_key = proof.clone();
    wrong_key.public_key_compressed.replace_range(..2, "02");
    assert!(verify(&wrong_key).is_err());
    let mut wrong_message = proof.clone();
    wrong_message.handle.push('x');
    assert!(verify(&wrong_message).is_err());
    let mut wrong_signature = proof;
    wrong_signature.signature_hex.replace_range(..2, "08");
    assert!(verify(&wrong_signature).is_err());
}

#[test]
fn proof_verifier_reuses_signature_result_without_accepting_tampered_fields() {
    let proof = fixture();
    verify(&proof).unwrap();

    let mut wrong_key = proof.clone();
    wrong_key.public_key_compressed.replace_range(..2, "00");
    assert!(verify(&wrong_key)
        .unwrap_err()
        .to_string()
        .contains("public key mismatch"));

    let mut wrong_message = proof.clone();
    wrong_message.message.push('!');
    assert!(verify(&wrong_message)
        .unwrap_err()
        .to_string()
        .contains("canonical message mismatch"));

    let mut wrong_signature = proof;
    wrong_signature.signature_hex.replace_range(..2, "ff");
    assert!(verify(&wrong_signature).is_err());
}

#[test]
fn submission_acknowledgements_must_identify_the_exact_saved_proof() {
    let proof = fixture();
    let valid = serde_json::json!({"ok":true,"submission":{"id":6,"curveId":proof.curve_id,
        "round":proof.beacon.round,"handle":proof.handle,"signatureHex":proof.signature_hex,
        "publicKeyHex":proof.public_key_compressed}});
    validate_submission_receipt(&proof, &valid).unwrap();
    for field in [
        "id",
        "curveId",
        "round",
        "handle",
        "signatureHex",
        "publicKeyHex",
    ] {
        let mut bad = valid.clone();
        bad["submission"][field] = serde_json::Value::Null;
        assert!(
            validate_submission_receipt(&proof, &bad).is_err(),
            "{field}"
        );
    }
    let mut bad = valid;
    bad["ok"] = false.into();
    assert!(validate_submission_receipt(&proof, &bad).is_err());
}

#[test]
fn published_bundle_reconciliation_requires_the_exact_signed_proof() {
    let proof = fixture();
    let bundle = serde_json::json!({
        "schema": "ecdlp.live/offline-verification-bundle/v1",
        "drand": {"round": proof.beacon.round,
            "randomnessHex": proof.beacon.randomness,
            "signatureHex": proof.beacon.signature},
        "curve": {"id": proof.curve_id,
            "derivedPublicKey": {"compressedHex": proof.public_key_compressed}},
        "proof": {"id": 6, "curveId": proof.curve_id,
            "handle": proof.handle, "canonicalMessage": proof.message,
            "signatureHex": proof.signature_hex, "solveMs": 622,
            "verifiedAtMs": 1796515200622_u64}
    });
    let receipt = receipt_from_published_bundle(&proof, 6, &bundle).unwrap();
    validate_submission_receipt(&proof, &receipt).unwrap();
    assert_eq!(receipt["source"], "published-proof-bundle");
    assert!(receipt_from_published_bundle(&proof, 7, &bundle).is_none());
    for (section, field) in [
        ("drand", "round"),
        ("drand", "randomnessHex"),
        ("drand", "signatureHex"),
        ("curve", "id"),
        ("proof", "id"),
        ("proof", "curveId"),
        ("proof", "handle"),
        ("proof", "canonicalMessage"),
        ("proof", "signatureHex"),
        ("proof", "solveMs"),
        ("proof", "verifiedAtMs"),
    ] {
        let mut wrong = bundle.clone();
        wrong[section][field] = serde_json::Value::Null;
        assert!(
            receipt_from_published_bundle(&proof, 6, &wrong).is_none(),
            "{section}.{field}"
        );
    }
    let mut wrong = bundle.clone();
    wrong["curve"]["derivedPublicKey"]["compressedHex"] = serde_json::Value::Null;
    assert!(receipt_from_published_bundle(&proof, 6, &wrong).is_none());
    let mut wrong = bundle;
    wrong["schema"] = "unknown".into();
    assert!(receipt_from_published_bundle(&proof, 6, &wrong).is_none());
}

#[test]
fn duplicate_submission_reconciles_from_exact_public_proof_bundle() {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        time::Duration,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let proof = fixture();
    let bundle = serde_json::json!({
        "schema": "ecdlp.live/offline-verification-bundle/v1",
        "drand": {"round": proof.beacon.round,
            "randomnessHex": proof.beacon.randomness,
            "signatureHex": proof.beacon.signature},
        "curve": {"id": proof.curve_id,
            "derivedPublicKey": {"compressedHex": proof.public_key_compressed}},
        "proof": {"id": 6, "curveId": proof.curve_id,
            "handle": proof.handle, "canonicalMessage": proof.message,
            "signatureHex": proof.signature_hex, "solveMs": 622,
            "verifiedAtMs": 1796515200622_u64}
    });
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        for (index, expected_path) in ["/api/submissions", "/api/proof/6/bundle"]
            .into_iter()
            .enumerate()
        {
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "missing mock request {index}");
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            assert!(first.contains(expected_path), "{first}");
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                assert!(!line.is_empty(), "truncated mock request");
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut request_body = vec![0; length];
            reader.read_exact(&mut request_body).unwrap();
            let (status, body) = if index == 0 {
                (
                    "409 Conflict",
                    serde_json::json!({"error":"already recorded","existingId":6}).to_string(),
                )
            } else {
                ("200 OK", bundle.to_string())
            };
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(3))
        .redirects(0)
        .build();
    let receipt = submit_receipt_at(&proof, &agent, &origin).unwrap();
    assert_eq!(receipt["submission"]["id"], 6);
    assert_eq!(receipt["reconciled"], true);
    validate_submission_receipt(&proof, &receipt).unwrap();
    server.join().unwrap();
}

#[test]
fn published_proof_and_serialization_verify() {
    let proof: Proof = serde_json::from_str(&serde_json::to_string(&fixture()).unwrap()).unwrap();
    verify(&proof).unwrap();
}

#[test]
fn a_lost_submission_ack_is_reconciled_with_the_same_signature() {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        time::Duration,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let proof = fixture();
    let expected_signature = proof.signature_hex.clone();
    let entry = serde_json::json!({"id":6,"curveId":proof.curve_id,"round":proof.beacon.round,
        "handle":proof.handle,"signatureHex":proof.signature_hex,"publicKeyHex":proof.public_key_compressed});
    // Bound accept polling as well as each socket: a broken client must not hang CI.
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        for request in 0..3 {
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "missing mock request {request}");
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                assert!(!line.is_empty(), "truncated mock request");
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse::<usize>().unwrap();
                    assert!(length < 65536);
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            if request < 2 {
                assert!(first.starts_with("POST /api/submissions "));
                let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(payload["signature_hex"], expected_signature);
            } else {
                assert!(first.starts_with(
                    "GET /api/leaderboard?scope=daily&curve=ecdlp-36&date=2026-12-06 "
                ));
            }
            if request == 0 {
                continue;
            } // Server recorded proof, but its ACK was lost.
            let (code, body) = if request == 1 {
                (
                    "409 Conflict",
                    "{\"error\":\"already recorded\"}".to_owned(),
                )
            } else {
                ("200 OK", serde_json::json!({"entries":[entry]}).to_string())
            };
            write!(stream, "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(3))
        .redirects(0)
        .build();
    let original = serde_json::to_vec(&proof).unwrap();
    assert!(submit_receipt_at(&proof, &agent, &origin).is_err());
    let verified = VerifiedProof::new(proof.clone()).unwrap();
    let receipt = post_verified_receipt_at_checked(&verified, &agent, &origin, false).unwrap();
    assert_eq!(receipt["reconciled"], true);
    validate_submission_receipt(&proof, &receipt).unwrap();
    assert_eq!(serde_json::to_vec(&proof).unwrap(), original);
    server.join().unwrap();
}

#[test]
fn tampering_with_signed_or_derived_fields_is_rejected() {
    for mutation in 0..8 {
        let mut proof = fixture();
        match mutation {
            0 => proof.handle = "another_solver".into(),
            1 => proof.beacon.round += 28800,
            2 => proof.beacon.randomness = "00".repeat(32),
            3 => proof.signature_hex = "00".repeat(10),
            4 => proof.public_key_compressed = "00".repeat(6),
            5 => proof.message.push('x'),
            6 => proof.curve_id = "ecdlp-52".into(),
            _ => proof.schema = "unknown".into(),
        }
        assert!(verify(&proof).is_err(), "mutation {mutation}");
    }
}

#[test]
fn forged_beacon_with_matching_hash_fails_pairing() {
    let mut b = fixture().beacon;
    b.round += 28800; // randomness hash still matches signature; only BLS can detect this
    assert!(verify_beacon(&b).is_err());
    b.signature = "00".repeat(48);
    b.randomness = hex::encode(Sha256::digest([0u8; 48]));
    assert!(verify_beacon(&b).is_err());
}

#[test]
fn date_round_boundaries_and_extremes() {
    assert_eq!(daily_round(Some("2026-12-06")).unwrap(), 34570612);
    assert!(daily_round(Some("2023-08-23")).is_err());
    assert!(daily_round(Some("2026-02-30")).is_err());
    for round in [0, 1, 34570611, 34570613, u64::MAX] {
        assert!(validate_daily_round(round).is_err());
    }
    validate_daily_round(34570612).unwrap();
    assert_eq!(daily_round(Some("2026-12-07")).unwrap(), 34570612 + 28800);
}

#[test]
fn file_overwrite_is_rejected_and_oversized_inputs_fail() {
    let path = std::env::temp_dir().join(format!(
        "ecdlp-test-{}-{}.json",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    save_new(&path, &fixture()).unwrap();
    assert!(save_new(&path, &fixture()).is_err());
    verify(&read_proof(&path).unwrap()).unwrap();
    fs::write(&path, vec![b' '; 65537]).unwrap();
    assert!(read_proof(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn cli_rejects_zero_workers_unsupported_curves_and_bad_handles() {
    for args in [
        vec!["tool", "solve", "--handle", "example", "--threads", "0"],
        vec!["tool", "solve", "--handle", "example", "--curve", "unknown"],
        vec!["tool", "solve", "--handle", "@bad"],
        vec!["tool", "bench", "--dp-bits", "31"],
    ] {
        assert!(Cli::try_parse_from(args).is_err());
    }
}

#[test]
fn solve_requires_an_explicit_handle() {
    assert!(Cli::try_parse_from(["tool", "solve"]).is_err());
    assert!(Cli::try_parse_from(["tool", "solve", "--handle", "example"]).is_ok());
}

#[cfg(feature = "cuda")]
#[test]
fn public_table_preparation_requires_a_cache_but_no_beacon_or_handle() {
    assert!(Cli::try_parse_from(["tool", "cuda-prepare-table"]).is_err());
    assert!(matches!(
        Cli::try_parse_from([
            "tool",
            "cuda-prepare-table",
            "--curve",
            "ecdlp-80",
            "--table-cache",
            "public-table.bin",
        ]),
        Ok(Cli {
            command: Command::CudaPrepareTable(_)
        })
    ));
}
