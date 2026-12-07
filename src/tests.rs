use super::*;
use sha2::{Digest, Sha256};

fn fixture() -> Proof {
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
fn published_proof_and_serialization_verify() {
    let proof: Proof = serde_json::from_str(&serde_json::to_string(&fixture()).unwrap()).unwrap();
    verify(&proof).unwrap();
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
