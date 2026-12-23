// Beacon verification adapted from grittygrease/ecdlp.live, revision
// a42866b2e0b27e3138e21fca99600efe1fdbb139, crates/ecdlp-solver/src/main.rs.
use crate::Result;
use bls12_381::hash_to_curve::{ExpandMsgXmd, HashToCurve};
use bls12_381::{multi_miller_loop, G1Affine, G1Projective, G2Affine, G2Prepared, Gt};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

// Request timeouts cannot interrupt the platform's synchronous DNS resolver.
// Bound outstanding helper threads as well as how long their callers wait.
static HTTP_WORKERS: AtomicUsize = AtomicUsize::new(0);
pub(super) struct HttpWorkerPermit {
    _private: (),
}
pub(super) fn try_http_worker() -> Option<HttpWorkerPermit> {
    // Keep the declared Rust 1.89 floor without using the deprecated
    // fetch_update name or its newer try_update replacement.
    let mut current = HTTP_WORKERS.load(Ordering::Acquire);
    loop {
        if current >= 16 {
            return None;
        }
        match HTTP_WORKERS.compare_exchange_weak(
            current,
            current + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return Some(HttpWorkerPermit { _private: () }),
            Err(observed) => current = observed,
        }
    }
}
impl Drop for HttpWorkerPermit {
    fn drop(&mut self) {
        HTTP_WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}

struct StopBeaconWorkers(Arc<AtomicBool>);
impl Drop for StopBeaconWorkers {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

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
    fetch_beacon_racing_with_agent(round, &beacon_race_agent())
}

/// Agent for beacon races; reuse it across retries to keep TLS sessions warm.
pub fn beacon_race_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(3))
        .redirects(0)
        .user_agent(concat!("ecdlp-participant/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// The caller may keep this agent's TLS sessions warm before the daily anchor.
pub fn fetch_beacon_racing_with_agent(round: u64, agent: &ureq::Agent) -> Result<Beacon> {
    fetch_beacon_racing_with_agent_for(round, agent, Duration::from_secs(4))
}

pub fn fetch_beacon_racing_with_agent_for(
    round: u64,
    agent: &ureq::Agent,
    budget: Duration,
) -> Result<Beacon> {
    fetch_beacon_racing_with_agent_for_staggered(round, agent, budget, Duration::ZERO)
}

/// Start the official next-round long poll immediately and the remaining
/// mirrors after `mirror_delay`. The signed round check applies to every path.
pub fn fetch_beacon_racing_with_agent_for_staggered(
    round: u64,
    agent: &ureq::Agent,
    budget: Duration,
    mirror_delay: Duration,
) -> Result<Beacon> {
    // The official next-round feed starts first when mirror_delay is set.
    // Once active, all other sources race independently as fallbacks.
    let mut sources = Vec::with_capacity(DRAND_HOSTS.len() + 3);
    sources.push(BeaconSource {
        url: format!(
            "https://{}/{DRAND_CHAIN_HASH}/public/{round}",
            DRAND_HOSTS[0]
        ),
        format: BeaconFormat::Drand,
    });
    sources.push(BeaconSource {
        url: SITE_BEACON_URL.into(),
        format: BeaconFormat::SiteOverview,
    });
    // The official v2 next-round endpoint holds the request until a new
    // quicknet signature is available. An early or stale response is treated
    // exactly like any other mirror: only the requested, verified round wins.
    sources.push(BeaconSource {
        url: drand_v2_next_round_url(),
        format: BeaconFormat::DrandV2Next,
    });
    sources.push(BeaconSource {
        url: drand_v2_round_url(round),
        format: BeaconFormat::DrandV2,
    });
    sources.extend(DRAND_HOSTS[1..].iter().map(|host| BeaconSource {
        url: format!("https://{host}/{DRAND_CHAIN_HASH}/public/{round}"),
        format: BeaconFormat::Drand,
    }));
    race_beacon_sources_with_delay(
        round,
        agent,
        &sources,
        budget.min(Duration::from_secs(4)),
        mirror_delay,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BeaconFormat {
    Drand,
    DrandV2,
    DrandV2Next,
    SiteOverview,
}

#[derive(Clone)]
struct BeaconSource {
    url: String,
    format: BeaconFormat,
}

#[derive(Deserialize)]
struct SiteOverview {
    beacon: Option<SiteOverviewBeacon>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteOverviewBeacon {
    round: u64,
    randomness_hex: String,
    signature_hex: String,
}

#[derive(Deserialize)]
struct DrandV2Beacon {
    round: u64,
    signature: String,
}

fn parse_beacon_source(body: &str, format: BeaconFormat) -> Result<Beacon> {
    match format {
        BeaconFormat::Drand => Ok(serde_json::from_str(body)?),
        BeaconFormat::DrandV2 | BeaconFormat::DrandV2Next => {
            // The official v2 response omits randomness. Quicknet defines it
            // as SHA-256 of the raw signature, and verify_beacon still checks
            // both that relationship and the pinned-key BLS signature.
            let v2: DrandV2Beacon = serde_json::from_str(body)?;
            let signature = hex::decode(&v2.signature)?;
            Ok(Beacon {
                round: v2.round,
                randomness: hex::encode(Sha256::digest(signature)),
                signature: v2.signature,
            })
        }
        BeaconFormat::SiteOverview => {
            let site: SiteOverview = serde_json::from_str(body)?;
            let beacon = site.beacon.ok_or("site has not published a beacon")?;
            Ok(Beacon {
                round: beacon.round,
                randomness: beacon.randomness_hex,
                signature: beacon.signature_hex,
            })
        }
    }
}

#[cfg(test)]
fn race_beacon_urls(
    round: u64,
    agent: &ureq::Agent,
    urls: &[String],
    budget: Duration,
) -> Result<Beacon> {
    let sources = urls
        .iter()
        .map(|url| BeaconSource {
            url: url.clone(),
            format: BeaconFormat::Drand,
        })
        .collect::<Vec<_>>();
    race_beacon_sources(round, agent, &sources, budget)
}

#[cfg(test)]
fn race_beacon_sources(
    round: u64,
    agent: &ureq::Agent,
    sources: &[BeaconSource],
    budget: Duration,
) -> Result<Beacon> {
    race_beacon_sources_with_delay(round, agent, sources, budget, Duration::ZERO)
}

fn race_beacon_sources_with_delay(
    round: u64,
    agent: &ureq::Agent,
    sources: &[BeaconSource],
    budget: Duration,
    mirror_delay: Duration,
) -> Result<Beacon> {
    if budget.is_zero() {
        return Err("beacon deadline elapsed".into());
    }
    let deadline = Instant::now() + budget;
    let mirror_start = Instant::now() + mirror_delay;
    let stop = StopBeaconWorkers(Arc::new(AtomicBool::new(false)));
    let (send, receive) = mpsc::channel();
    // Keep each mirror's most recent error visible even if its request is
    // still unwinding when the caller's deadline expires.
    let last_errors: Vec<_> = sources
        .iter()
        .map(|_| Arc::new(Mutex::new(None::<String>)))
        .collect();
    for (source, last_error_slot) in sources.iter().zip(&last_errors) {
        let Some(permit) = try_http_worker() else {
            let _ = send.send(Err(format!("{}: HTTP helper limit reached", source.url)));
            continue;
        };
        let (agent, worker_send, cancelled, source) =
            (agent.clone(), send.clone(), stop.0.clone(), source.clone());
        let start_at = if source.format == BeaconFormat::DrandV2Next {
            None
        } else {
            Some(mirror_start)
        };
        let last_error_slot = Arc::clone(last_error_slot);
        if let Err(error) = thread::Builder::new()
            .name("beacon-mirror".into())
            .spawn(move || {
                let _permit = permit;
                if let Some(start_at) = start_at {
                    while Instant::now() < start_at {
                        if cancelled.load(Ordering::Acquire) || Instant::now() >= deadline {
                            return;
                        }
                        thread::sleep(
                            start_at
                                .saturating_duration_since(Instant::now())
                                .min(Duration::from_millis(10)),
                        );
                    }
                }
                let mut last_error = "no verified response".to_string();
                let mut unpublished: bool;
                // Retry a newly available round independently on each mirror:
                // a fast mirror's first 404/503 must not wait for a slow peer.
                // Keep polling for the caller's whole budget (at most 4 s):
                // a fixed attempt count can run out before publication on a
                // warm low-latency connection. Back off after the first second.
                let polling_started = Instant::now();
                loop {
                    if cancelled.load(Ordering::Acquire) {
                        return;
                    }
                    if Instant::now() >= deadline {
                        break;
                    }
                    let attempt = || -> Result<Beacon> {
                        let request_limit = if source.format == BeaconFormat::DrandV2Next {
                            Duration::from_secs(3)
                        } else {
                            Duration::from_millis(500)
                        };
                        let response = agent
                            .get(&source.url)
                            .timeout(
                                deadline
                                    .saturating_duration_since(Instant::now())
                                    .min(request_limit),
                            )
                            .call()?;
                        let beacon = parse_beacon_source(&read_response(response)?, source.format)?;
                        if beacon.round != round {
                            return Err("beacon mirror returned a different round".into());
                        }
                        verify_beacon(&beacon)?;
                        Ok(beacon)
                    };
                    match attempt() {
                        Ok(beacon) => {
                            let _ = worker_send.send(Ok(beacon));
                            return;
                        }
                        Err(error) => {
                            last_error = error.to_string();
                            *last_error_slot.lock().unwrap() =
                                Some(format!("{}: {error}", source.url));
                            unpublished = matches!(
                                error.downcast_ref::<ureq::Error>(),
                                Some(ureq::Error::Status(404 | 425, _))
                            );
                            let retry = match error.downcast_ref::<ureq::Error>() {
                                Some(ureq::Error::Status(status, _)) => {
                                    !(400..500).contains(status)
                                        || matches!(*status, 404 | 408 | 425)
                                }
                                _ => true,
                            };
                            if !retry {
                                let _ = worker_send.send(Err(format!("{}: {error}", source.url)));
                                return;
                            }
                        }
                    }
                    if cancelled.load(Ordering::Acquire) {
                        return;
                    }
                    // Poll an unpublished round (404/425) quickly; back off
                    // further on server or transport errors after the first
                    // second so a failing mirror is not hammered.
                    let pause = if polling_started.elapsed() < Duration::from_secs(1) {
                        Duration::from_millis(20)
                    } else if unpublished {
                        Duration::from_millis(100)
                    } else {
                        Duration::from_millis(250)
                    };
                    thread::sleep(
                        deadline
                            .saturating_duration_since(Instant::now())
                            .min(pause),
                    );
                }
                let _ = worker_send.send(Err(format!("{}: {last_error}", source.url)));
            })
        {
            let _ = send.send(Err(format!("cannot start beacon helper: {error}")));
        }
    }
    drop(send);
    let mut errors = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            errors.push("beacon deadline elapsed".into());
            break;
        }
        match receive.recv_timeout(remaining) {
            Ok(Ok(beacon)) => return Ok(beacon),
            Ok(Err(error)) => errors.push(error),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                errors.push("beacon deadline elapsed".into());
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    for slot in &last_errors {
        if let Ok(last) = slot.lock() {
            if let Some(error) = last.as_ref() {
                if !errors.contains(error) {
                    errors.push(error.clone());
                }
            }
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
    fetch_beacon_racing(round)
}
pub(super) const DRAND_CHAIN_HASH: &str =
    "52db9ba70e0cc0f6eaf7803dd07447a1f5477735fd3f661792ba94600c84e971";
pub(super) fn drand_v2_round_url(round: u64) -> String {
    format!("https://api.drand.sh/v2/chains/{DRAND_CHAIN_HASH}/rounds/{round}")
}
pub(super) fn drand_v2_next_round_url() -> String {
    format!("https://api.drand.sh/v2/chains/{DRAND_CHAIN_HASH}/rounds/next")
}
pub(super) const SITE_BEACON_URL: &str = "https://ecdlp.live/api/overview";
// All four are official HTTP relays for the same pinned quicknet chain. The
// first result is still accepted only after its round and BLS signature pass.
pub(super) const DRAND_HOSTS: [&str; 4] = [
    "drand.cloudflare.com",
    "api.drand.sh",
    "api2.drand.sh",
    "api3.drand.sh",
];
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

// The next quicknet round is public before its signature is published. Keep
// only one round's pairing target; a different round always takes the original
// joint-check path until explicitly prepared by its caller.
static PREPARED_QUICKNET_ROUND: OnceLock<Mutex<Option<(u64, Gt)>>> = OnceLock::new();

fn prepared_round_target(round: u64) -> Option<Gt> {
    PREPARED_QUICKNET_ROUND
        .get_or_init(|| Mutex::new(None))
        .lock()
        .expect("prepared quicknet round lock")
        .as_ref()
        .and_then(|(cached_round, target)| (*cached_round == round).then_some(*target))
}

fn quicknet_round_hash(round: u64) -> G1Affine {
    let msg_digest: [u8; 32] = Sha256::digest(round.to_be_bytes()).into();
    G1Affine::from(
        <G1Projective as HashToCurve<ExpandMsgXmd<Sha256>>>::hash_to_curve(
            [msg_digest.as_slice()],
            DRAND_QUICKNET_DST,
        ),
    )
}

/// Prepare the public pairing target for a known future round before the
/// latency-sensitive signature arrives. This never authenticates a beacon.
pub fn prewarm_beacon_round(round: u64) {
    if prepared_round_target(round).is_some() {
        return;
    }
    let (_, public_key) = prepared_quicknet_points();
    let hash = quicknet_round_hash(round);
    let target = multi_miller_loop(&[(&hash, public_key)]).final_exponentiation();
    *PREPARED_QUICKNET_ROUND
        .get_or_init(|| Mutex::new(None))
        .lock()
        .expect("prepared quicknet round lock") = Some((round, target));
}

fn quicknet_pairing_matches(
    signature: &G1Affine,
    round: u64,
    target: Option<Gt>,
    generator: &G2Prepared,
    public_key: &G2Prepared,
) -> bool {
    if let Some(expected) = target {
        multi_miller_loop(&[(signature, generator)]).final_exponentiation() == expected
    } else {
        let negative_hash = -quicknet_round_hash(round);
        multi_miller_loop(&[(signature, generator), (&negative_hash, public_key)])
            .final_exponentiation()
            == Gt::identity()
    }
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

    // 4. A caller may have prepared e(H(round), PK) before the signature's
    // publication. Otherwise retain the original joint Miller-loop equation.
    // Every arriving signature still receives a full pairing check.
    let valid = quicknet_pairing_matches(
        &sig_g1,
        round,
        prepared_round_target(round),
        generator,
        public_key,
    );
    if !valid {
        return Err(format!(
            "BLS12-381 pairing verification FAILED for drand quicknet round {}",
            round
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod test_network {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{SocketAddr, TcpListener},
        sync::Mutex,
    };

    pub fn serve(replies: Vec<(u16, String)>) -> (String, thread::JoinHandle<()>) {
        serve_after(replies, None)
    }

    pub fn serve_after(
        replies: Vec<(u16, String)>,
        first_response_gate: Option<mpsc::Receiver<()>>,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/beacon", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let task = thread::spawn(move || {
            let mut first_response_gate = first_response_gate;
            let deadline = Instant::now()
                + Duration::from_secs(if first_response_gate.is_some() { 6 } else { 3 });
            for (status, body) in replies {
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < deadline, "missing mock HTTP request");
                            thread::sleep(Duration::from_millis(1));
                        }
                        Err(error) => panic!("{error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(1)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(1)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.windows(4).any(|x| x == b"\r\n\r\n") {
                    let mut buffer = [0; 512];
                    let read = stream.read(&mut buffer).unwrap();
                    assert!(read > 0 && request.len() + read <= 8192);
                    request.extend_from_slice(&buffer[..read]);
                }
                if let Some(gate) = first_response_gate.take() {
                    gate.recv_timeout(Duration::from_secs(3))
                        .expect("slow mirror did not enter controlled DNS before fast response");
                }
                write!(stream,"HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        (url, task)
    }

    pub fn blocked_dns() -> (ureq::Agent, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered_send, entered_receive) = mpsc::channel();
        let (release_send, release_receive) = mpsc::channel();
        let release = Mutex::new(release_receive);
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(10))
            .resolver(move |_: &str| -> std::io::Result<Vec<SocketAddr>> {
                let _ = entered_send.send(());
                let _ = release.lock().unwrap().recv_timeout(Duration::from_secs(3));
                Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "controlled DNS failure",
                ))
            })
            .build();
        (agent, entered_receive, release_send)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site_overview(beacon: &Beacon) -> String {
        serde_json::json!({
            "beacon": {
                "round": beacon.round,
                "randomnessHex": beacon.randomness,
                "signatureHex": beacon.signature,
                "blsVerified": true
            },
            "curves": []
        })
        .to_string()
    }

    #[test]
    fn site_overview_beacon_is_verified_against_the_pinned_drand_key() {
        let beacon = crate::tests::fixture().beacon;
        let parsed =
            parse_beacon_source(&site_overview(&beacon), BeaconFormat::SiteOverview).unwrap();
        assert_eq!(parsed.round, beacon.round);
        assert_eq!(parsed.randomness, beacon.randomness);
        verify_beacon(&parsed).unwrap();
        let mut forged: serde_json::Value = serde_json::from_str(&site_overview(&beacon)).unwrap();
        forged["beacon"]["signatureHex"] = serde_json::json!("00".repeat(48));
        let parsed = parse_beacon_source(&forged.to_string(), BeaconFormat::SiteOverview).unwrap();
        assert!(verify_beacon(&parsed).is_err());
        assert!(parse_beacon_source("{\"beacon\":null}", BeaconFormat::SiteOverview).is_err());
    }

    #[test]
    fn drand_v2_derives_randomness_but_still_requires_a_valid_signature() {
        let beacon = crate::tests::fixture().beacon;
        let body = serde_json::json!({"round": beacon.round, "signature": beacon.signature});
        let parsed = parse_beacon_source(&body.to_string(), BeaconFormat::DrandV2).unwrap();
        assert_eq!(parsed.round, beacon.round);
        assert_eq!(parsed.randomness, beacon.randomness);
        assert_eq!(parsed.signature, beacon.signature);
        verify_beacon(&parsed).unwrap();

        let forged = serde_json::json!({"round": beacon.round, "signature": "00".repeat(48)});
        let parsed = parse_beacon_source(&forged.to_string(), BeaconFormat::DrandV2).unwrap();
        assert!(verify_beacon(&parsed).is_err());
        assert!(parse_beacon_source(
            &serde_json::json!({"round": beacon.round, "signature": "zz"}).to_string(),
            BeaconFormat::DrandV2
        )
        .is_err());
    }

    #[test]
    fn drand_v2_race_retries_a_stale_round_and_authenticates_the_next_one() {
        let beacon = crate::tests::fixture().beacon;
        let v2 =
            |round| serde_json::json!({"round": round, "signature": beacon.signature}).to_string();
        let (url, server) =
            test_network::serve(vec![(200, v2(beacon.round - 1)), (200, v2(beacon.round))]);
        let fetched = race_beacon_sources(
            beacon.round,
            &http_agent(),
            &[BeaconSource {
                url,
                format: BeaconFormat::DrandV2,
            }],
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(fetched.randomness, beacon.randomness);
        assert_eq!(fetched.signature, beacon.signature);
        server.join().unwrap();
    }

    #[test]
    fn drand_v2_next_feed_can_deliver_after_the_short_poll_limit() {
        let beacon = crate::tests::fixture().beacon;
        let body =
            serde_json::json!({"round": beacon.round, "signature": beacon.signature}).to_string();
        let (release_send, release_receive) = mpsc::channel();
        let (url, server) = test_network::serve_after(vec![(200, body)], Some(release_receive));
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(800));
            release_send.send(()).unwrap();
        });
        let fetched = race_beacon_sources(
            beacon.round,
            &http_agent(),
            &[BeaconSource {
                url,
                format: BeaconFormat::DrandV2Next,
            }],
            Duration::from_secs(3),
        )
        .unwrap();
        assert_eq!(fetched.randomness, beacon.randomness);
        assert_eq!(fetched.signature, beacon.signature);
        release.join().unwrap();
        server.join().unwrap();
    }

    #[test]
    fn staggered_race_delays_rapid_mirrors_but_not_the_next_round_feed() {
        let beacon = crate::tests::fixture().beacon;
        let body = serde_json::to_string(&beacon).unwrap();
        let (mirror_url, mirror_server) = test_network::serve(vec![(200, body)]);
        let started = Instant::now();
        let mirror = race_beacon_sources_with_delay(
            beacon.round,
            &http_agent(),
            &[BeaconSource {
                url: mirror_url,
                format: BeaconFormat::Drand,
            }],
            Duration::from_secs(2),
            Duration::from_millis(120),
        )
        .unwrap();
        assert_eq!(mirror.signature, beacon.signature);
        assert!(started.elapsed() >= Duration::from_millis(100));
        mirror_server.join().unwrap();

        let next_body =
            serde_json::json!({"round": beacon.round, "signature": beacon.signature}).to_string();
        let (next_url, next_server) = test_network::serve(vec![(200, next_body)]);
        let started = Instant::now();
        let next = race_beacon_sources_with_delay(
            beacon.round,
            &http_agent(),
            &[BeaconSource {
                url: next_url,
                format: BeaconFormat::DrandV2Next,
            }],
            Duration::from_secs(2),
            Duration::from_secs(1),
        )
        .unwrap();
        assert_eq!(next.signature, beacon.signature);
        assert!(started.elapsed() < Duration::from_millis(900));
        next_server.join().unwrap();
    }

    #[test]
    fn stale_site_overview_retries_until_the_requested_signed_round() {
        let beacon = crate::tests::fixture().beacon;
        let mut stale = beacon.clone();
        stale.round -= 1;
        let (url, server) = test_network::serve(vec![
            (200, site_overview(&stale)),
            (200, site_overview(&beacon)),
        ]);
        let result = race_beacon_sources(
            beacon.round,
            &http_agent(),
            &[BeaconSource {
                url,
                format: BeaconFormat::SiteOverview,
            }],
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(result.signature, beacon.signature);
        server.join().unwrap();
    }

    #[test]
    fn a_fast_mirror_retries_without_waiting_for_its_blocked_peer() {
        let beacon = crate::tests::fixture().beacon;
        let (blocked, entered, release) = test_network::blocked_dns();
        let (url, server) = test_network::serve_after(
            vec![
                (503, "{}".into()),
                (200, serde_json::to_string(&beacon).unwrap()),
            ],
            Some(entered),
        );
        // Use one resolver: loopback requests bypass resolution, whereas the
        // other name blocks. Both mirrors share the same production agent.
        let agent = ureq::AgentBuilder::new()
            .resolver(
                move |host: &str| -> std::io::Result<Vec<std::net::SocketAddr>> {
                    use std::net::ToSocketAddrs;
                    if host.starts_with("127.0.0.1:") {
                        host.to_socket_addrs().map(Iterator::collect)
                    } else {
                        // Keep the controlled resolver's owned agent alive and
                        // execute its blocked request inside this DNS callback.
                        let _ = blocked.get("http://blocked.invalid/").call();
                        Err(std::io::Error::new(
                            std::io::ErrorKind::NotFound,
                            "blocked peer",
                        ))
                    }
                },
            )
            .build();
        let result = race_beacon_urls(
            beacon.round,
            &agent,
            &[url, "http://slow.invalid/".into()],
            Duration::from_secs(4),
        )
        .unwrap();
        assert_eq!(result.signature, beacon.signature);
        let _ = release.send(());
        server.join().unwrap();
    }

    #[test]
    fn future_round_can_arrive_after_sixteen_early_retry_responses() {
        let beacon = crate::tests::fixture().beacon;
        let mut replies = vec![(425, "{}".into()); 16];
        replies.push((200, serde_json::to_string(&beacon).unwrap()));
        let (url, server) = test_network::serve(replies);
        let result =
            race_beacon_urls(beacon.round, &http_agent(), &[url], Duration::from_secs(2)).unwrap();
        assert_eq!(result.signature, beacon.signature);
        server.join().unwrap();
    }

    #[test]
    fn a_mirror_keeps_polling_until_the_beacon_is_published() {
        let beacon = crate::tests::fixture().beacon;
        let mut replies = vec![(404, "{}".to_string()); 12];
        replies.push((200, serde_json::to_string(&beacon).unwrap()));
        let (url, server) = test_network::serve(replies);
        let result =
            race_beacon_urls(beacon.round, &http_agent(), &[url], Duration::from_secs(3)).unwrap();
        assert_eq!(result.signature, beacon.signature);
        server.join().unwrap();
    }

    #[test]
    fn a_mirror_that_retries_until_the_deadline_reports_its_last_error() {
        let (url, server) = test_network::serve(vec![(503, "{}".into()); 3]);
        let error = race_beacon_urls(
            34570612,
            &http_agent(),
            std::slice::from_ref(&url),
            Duration::from_millis(400),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(&url), "{error}");
        server.join().unwrap();
    }

    #[test]
    fn beacon_caller_deadline_includes_dns_outside_request_timeouts() {
        let (agent, entered, release) = test_network::blocked_dns();
        let started = Instant::now();
        assert!(race_beacon_urls(
            34570612,
            &agent,
            &["http://blocked.invalid/".into()],
            Duration::from_millis(250),
        )
        .is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
        entered.recv_timeout(Duration::from_secs(1)).unwrap();
        let _ = release.send(());
    }

    #[test]
    fn mirror_rejects_a_valid_beacon_for_the_wrong_round() {
        let beacon = crate::tests::fixture().beacon;
        let (url, server) =
            test_network::serve(vec![(200, serde_json::to_string(&beacon).unwrap())]);
        assert!(race_beacon_urls(
            beacon.round + 1,
            &http_agent(),
            &[url],
            Duration::from_millis(250),
        )
        .is_err());
        server.join().unwrap();
    }

    #[test]
    fn rate_limited_mirrors_are_not_polled_again() {
        let (url, server) = test_network::serve(vec![(429, "{}".into())]);
        let error =
            race_beacon_urls(34570612, &http_agent(), &[url], Duration::from_secs(1)).unwrap_err();
        assert!(error.to_string().contains("429"));
        server.join().unwrap();
    }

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
    fn prepared_round_target_matches_joint_verification_for_real_and_forged_signatures() {
        let beacons = [
            crate::tests::fixture().beacon,
            serde_json::from_str(include_str!("../fixtures/beacon-2026-12-08.json")).unwrap(),
        ];
        let (generator, public_key) = prepared_quicknet_points();
        for beacon in beacons {
            let bytes: [u8; 48] = hex::decode(&beacon.signature).unwrap().try_into().unwrap();
            let signature = G1Affine::from_compressed(&bytes).unwrap();
            let hash = quicknet_round_hash(beacon.round);
            let target = multi_miller_loop(&[(&hash, public_key)]).final_exponentiation();
            for candidate in [
                signature,
                -signature,
                G1Affine::generator(),
                G1Affine::from(G1Projective::from(signature).double()),
            ] {
                let prepared_matches = quicknet_pairing_matches(
                    &candidate,
                    beacon.round,
                    Some(target),
                    generator,
                    public_key,
                );
                assert_eq!(prepared_matches, candidate == signature);
                assert_eq!(
                    prepared_matches,
                    quicknet_pairing_matches(&candidate, beacon.round, None, generator, public_key,)
                );
            }
            prewarm_beacon_round(beacon.round);
            verify_beacon(&beacon).unwrap();
            assert!(verify_drand_quicknet_beacon(
                beacon.round + 1,
                &beacon.randomness,
                &beacon.signature,
            )
            .is_err());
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
