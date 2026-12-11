// Beacon verification adapted from grittygrease/ecdlp.live, revision
// a42866b2e0b27e3138e21fca99600efe1fdbb139, crates/ecdlp-solver/src/main.rs.
use crate::Result;
use bls12_381::hash_to_curve::{ExpandMsgXmd, HashToCurve};
use bls12_381::{multi_miller_loop, G1Affine, G1Projective, G2Affine, G2Prepared, Gt};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, sync::OnceLock, time::Duration};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Beacon {
    pub round: u64,
    pub randomness: String,
    pub signature: String,
}

pub fn randomness_bytes(s: &str) -> Result<[u8; 32]> {
    Ok(parse_32_bytes("randomness", s)?)
}
pub fn verify_beacon(b: &Beacon) -> Result<()> {
    Ok(verify_drand_quicknet_beacon(
        b.round,
        &b.randomness,
        &b.signature,
    )?)
}

pub fn daily_round(date: Option<&str>) -> Result<u64> {
    let date = match date {
        Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d")?,
        None => Utc::now().date_naive(),
    };
    let midnight = date
        .and_hms_opt(0, 0, 0)
        .ok_or("invalid date")?
        .and_utc()
        .timestamp();
    let diff = midnight - DRAND_GENESIS_TIME;
    if diff < 0 {
        return Err("date predates quicknet genesis".into());
    }
    Ok(((diff + DRAND_PERIOD - 1) / DRAND_PERIOD + 1) as u64)
}

pub fn validate_daily_round(round: u64) -> Result<()> {
    let offset = i64::try_from(round.checked_sub(1).ok_or("round must be positive")?)?
        .checked_mul(DRAND_PERIOD)
        .ok_or("round overflow")?;
    let timestamp = DRAND_GENESIS_TIME
        .checked_add(offset)
        .ok_or("round overflow")?;
    let date = chrono::DateTime::from_timestamp(timestamp, 0)
        .ok_or("round out of date range")?
        .date_naive();
    if daily_round(Some(&date.to_string()))? != round {
        return Err("round is not a daily 00:00 UTC anchor".into());
    }
    Ok(())
}

pub fn date_for_daily_round(round: u64) -> Result<NaiveDate> {
    validate_daily_round(round)?;
    let timestamp = DRAND_GENESIS_TIME + i64::try_from(round - 1)? * DRAND_PERIOD;
    Ok(chrono::DateTime::from_timestamp(timestamp, 0)
        .ok_or("round out of range")?
        .date_naive())
}

/// Race independent beacon mirrors for midnight participation. Every result is
/// still checked against the requested round and pinned quicknet public key.
pub fn fetch_beacon_racing(round: u64) -> Result<Beacon> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(3))
        .redirects(0)
        .user_agent(concat!("ecdlp-participant/", env!("CARGO_PKG_VERSION")))
        .build();
    fetch_beacon_racing_with_agent(round, &agent)
}

/// The caller may keep this agent's TLS sessions warm before the daily anchor.
pub fn fetch_beacon_racing_with_agent(round: u64, agent: &ureq::Agent) -> Result<Beacon> {
    let (send, receive) = std::sync::mpsc::channel();
    for host in ["api.drand.sh", "drand.cloudflare.com"] {
        let (agent, send) = (agent.clone(), send.clone());
        std::thread::spawn(move || {
            let attempt = || -> Result<Beacon> {
                let response = agent
                    .get(&format!("https://{host}/{DRAND_CHAIN_HASH}/public/{round}"))
                    .call()?;
                let beacon: Beacon = serde_json::from_str(&read_response(response)?)?;
                if beacon.round != round {
                    return Err("beacon mirror returned a different round".into());
                }
                verify_beacon(&beacon)?;
                Ok(beacon)
            };
            let _ = send.send(attempt().map_err(|e| format!("{host}: {e}")));
        });
    }
    drop(send);
    let mut errors = Vec::new();
    for result in receive {
        match result {
            Ok(beacon) => return Ok(beacon),
            Err(error) => errors.push(error),
        }
    }
    Err(format!("no verified beacon: {}", errors.join("; ")).into())
}

pub fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(15))
        .timeout_write(Duration::from_secs(15))
        .redirects(0)
        .user_agent(concat!("ecdlp-participant/", env!("CARGO_PKG_VERSION")))
        .build()
}
const MAX_JSON: u64 = 65536;
fn read_limited(reader: impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    reader.take(MAX_JSON + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JSON {
        return Err("JSON exceeds 64 KiB".into());
    }
    Ok(String::from_utf8(bytes)?)
}
pub fn read_bounded(path: &Path) -> Result<String> {
    read_limited(std::fs::File::open(path)?)
}
pub fn read_response(resp: ureq::Response) -> Result<String> {
    read_limited(resp.into_reader())
}

pub fn fetch_beacon(round: u64) -> Result<Beacon> {
    let agent = http_agent();
    let mut failures = Vec::new();
    for host in ["api.drand.sh", "drand.cloudflare.com"] {
        let attempt = || -> Result<Beacon> {
            let url = format!("https://{host}/{DRAND_CHAIN_HASH}/public/{round}");
            let resp = agent.get(&url).call()?;
            if resp.status() != 200 {
                return Err(format!("unexpected HTTP {}", resp.status()).into());
            }
            let beacon: Beacon = serde_json::from_str(&read_response(resp)?)?;
            if beacon.round != round {
                return Err("server returned wrong round".into());
            }
            verify_beacon(&beacon)?;
            Ok(beacon)
        };
        match attempt() {
            Ok(beacon) => return Ok(beacon),
            Err(e) => failures.push(format!("{host}: {e}")),
        }
    }
    Err(format!("failed to obtain verified beacon: {}", failures.join("; ")).into())
}
pub(super) const DRAND_CHAIN_HASH: &str =
    "52db9ba70e0cc0f6eaf7803dd07447a1f5477735fd3f661792ba94600c84e971";
const DRAND_QUICKNET_PUBKEY_HEX: &str = "83cf0f2896adee7eb8b5f01fcad3912212c437e0073e911fb90022d3e760183c8c4b450b6a0a6c3ac6a5776a2d1064510d1fec758c921cc22b0e17e63aaf4bcb5ed66304de9cf809bd274ca73bab4af5a6e9c76a4bc09e76eae8991ef5ece45a";
const DRAND_QUICKNET_DST: &[u8] = b"BLS_SIG_BLS12381G1_XMD:SHA-256_SSWU_RO_NUL_";
const DRAND_GENESIS_TIME: i64 = 1692803367;
const DRAND_PERIOD: i64 = 3;

fn prepared_quicknet_points() -> &'static (G2Prepared, G2Prepared) {
    static POINTS: OnceLock<(G2Prepared, G2Prepared)> = OnceLock::new();
    POINTS.get_or_init(|| {
        // These are fixed public parameters, independent of untrusted beacons.
        // Checked decompression still validates the pinned key's subgroup.
        let raw: [u8; 96] = hex::decode(DRAND_QUICKNET_PUBKEY_HEX)
            .expect("pinned quicknet key is hex")
            .try_into()
            .expect("pinned quicknet key has 96 bytes");
        let public_key =
            G2Affine::from_compressed(&raw).expect("pinned quicknet key is a prime-order point");
        assert!(!bool::from(public_key.is_identity()));
        (
            G2Prepared::from(G2Affine::generator()),
            G2Prepared::from(public_key),
        )
    })
}

/// Prepare only fixed public parameters before a latency-sensitive beacon fetch.
/// The arriving beacon still undergoes the full signature and subgroup checks.
pub fn prewarm_beacon_verification() {
    let _ = prepared_quicknet_points();
}

fn strip_hex_prefix(s: &str) -> String {
    s.trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

fn parse_32_bytes(label: &str, hex_str: &str) -> Result<[u8; 32], String> {
    let cleaned = strip_hex_prefix(hex_str);
    let raw = hex::decode(&cleaned).map_err(|e| format!("invalid {} hex: {}", label, e))?;
    raw.try_into()
        .map_err(|_| format!("{} must be exactly 32 bytes (64 hex chars)", label))
}

/// Cryptographically verify a League of Entropy `drand quicknet` (`bls-unchained-g1-rfc9380`) beacon
/// using pure-Rust BLS12-381 pairing + RFC 9380 SHA-256 hash-to-G1 against the pinned G2 public key.
pub fn verify_drand_quicknet_beacon(
    round: u64,
    randomness_hex: &str,
    signature_hex: &str,
) -> Result<(), String> {
    let rand_bytes = parse_32_bytes("beacon randomness", randomness_hex)?;
    let sig_clean = strip_hex_prefix(signature_hex);
    let sig_raw =
        hex::decode(&sig_clean).map_err(|e| format!("invalid beacon signature hex: {}", e))?;
    let sig_arr: [u8; 48] = sig_raw.try_into().map_err(|_| {
        "beacon BLS12-381 G1 signature must be exactly 48 bytes (96 hex chars)".to_string()
    })?;

    // 1. randomness == SHA-256(signature)
    let computed_rand: [u8; 32] = Sha256::digest(sig_arr).into();
    if computed_rand != rand_bytes {
        return Err("drand randomness does not match SHA-256(beacon signature)".to_string());
    }

    // 2. Decompress G1 signature (enforces curve equation + prime-order subgroup check)
    let sig_opt = G1Affine::from_compressed(&sig_arr);
    if !bool::from(sig_opt.is_some()) {
        return Err("beacon signature is not a valid compressed BLS12-381 G1 point".to_string());
    }
    let sig_g1 = sig_opt.unwrap();
    if bool::from(sig_g1.is_identity()) {
        return Err("beacon signature must not be the G1 identity point".to_string());
    }

    // 3. Reuse the two fixed, checked G2 points and their Miller-loop lines.
    let (generator, public_key) = prepared_quicknet_points();

    // 4. Hash message = SHA-256(be_u64(round)) to G1 via RFC 9380 SSWU_RO_NUL
    let msg_digest: [u8; 32] = Sha256::digest(round.to_be_bytes()).into();
    let hm_proj = <G1Projective as HashToCurve<ExpandMsgXmd<Sha256>>>::hash_to_curve(
        [msg_digest.as_slice()],
        DRAND_QUICKNET_DST,
    );
    let hm_g1 = G1Affine::from(hm_proj);

    // 5. The same equation as e(sig, G2) == e(H(m), PK), with one
    // simultaneous Miller loop and one final exponentiation. Each beacon
    // remains independently verified; no probabilistic signature batching.
    let negative_hash = -hm_g1;
    let check = multi_miller_loop(&[(&sig_g1, generator), (&negative_hash, public_key)])
        .final_exponentiation();
    if check != Gt::identity() {
        return Err(format!(
            "BLS12-381 pairing verification FAILED for drand quicknet round {}",
            round
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Retain the original two-pairing equation as an independent algorithmic
    // oracle for the joint check, including valid-subgroup forged signatures.
    fn separate_pairings(round: u64, signature: G1Affine) -> bool {
        let raw: [u8; 96] = hex::decode(DRAND_QUICKNET_PUBKEY_HEX)
            .unwrap()
            .try_into()
            .unwrap();
        let key = G2Affine::from_compressed(&raw).unwrap();
        let digest: [u8; 32] = Sha256::digest(round.to_be_bytes()).into();
        let hash = G1Affine::from(
            <G1Projective as HashToCurve<ExpandMsgXmd<Sha256>>>::hash_to_curve(
                [digest.as_slice()],
                DRAND_QUICKNET_DST,
            ),
        );
        !bool::from(signature.is_identity())
            && bls12_381::pairing(&signature, &G2Affine::generator())
                == bls12_381::pairing(&hash, &key)
    }

    #[test]
    fn joint_beacon_equation_matches_separate_pairings_and_rejects_forgeries() {
        let beacons = [
            crate::tests::fixture().beacon,
            serde_json::from_str(include_str!("../fixtures/beacon-2026-12-08.json")).unwrap(),
        ];
        for beacon in beacons {
            let bytes: [u8; 48] = hex::decode(&beacon.signature).unwrap().try_into().unwrap();
            let signature = G1Affine::from_compressed(&bytes).unwrap();
            let cases = [
                (beacon.round, signature, true),
                (beacon.round + 1, signature, false),
                (beacon.round, -signature, false),
                (beacon.round, G1Affine::generator(), false),
                (beacon.round, G1Affine::identity(), false),
                (
                    beacon.round,
                    G1Affine::from(G1Projective::from(signature).double()),
                    false,
                ),
            ];
            for (round, candidate, expected) in cases {
                let encoded = candidate.to_compressed();
                let randomness = hex::encode(Sha256::digest(encoded));
                assert_eq!(separate_pairings(round, candidate), expected);
                assert_eq!(
                    verify_drand_quicknet_beacon(round, &randomness, &hex::encode(encoded)).is_ok(),
                    expected
                );
            }
            verify_beacon(&beacon).unwrap();
        }
    }

    #[test]
    fn prepared_beacon_points_are_shared_across_concurrent_verifiers() {
        let handles = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    let beacon: Beacon =
                        serde_json::from_str(include_str!("../fixtures/beacon-2026-12-08.json"))
                            .unwrap();
                    verify_beacon(&beacon).unwrap();
                    prepared_quicknet_points() as *const _ as usize
                })
            })
            .collect::<Vec<_>>();
        let addresses = handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>();
        assert!(addresses.iter().all(|address| *address == addresses[0]));
    }

    #[test]
    fn joint_beacon_check_keeps_encoding_hash_and_subgroup_validation() {
        let beacon = crate::tests::fixture().beacon;
        let mut torsion = [0u8; 48];
        torsion[0] = 0x80; // Compressed (0, 2), on the curve but outside G1.
        assert!(bool::from(
            G1Affine::from_compressed_unchecked(&torsion).is_some()
        ));
        assert!(!bool::from(G1Affine::from_compressed(&torsion).is_some()));
        for bytes in [
            vec![0u8; 48],
            vec![0xff; 48],
            vec![0u8; 47],
            torsion.to_vec(),
        ] {
            assert!(verify_drand_quicknet_beacon(
                beacon.round,
                &hex::encode(Sha256::digest(&bytes)),
                &hex::encode(bytes),
            )
            .is_err());
        }
        assert!(
            verify_drand_quicknet_beacon(beacon.round, &"00".repeat(32), &beacon.signature,)
                .is_err()
        );
    }
}
