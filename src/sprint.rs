//! A small-curve midnight attempt with explicit all-time-record deadlines.
//! Solves are local and proofs are durable before any optional submission.
use super::*;
use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, TimeZone, Utc};
use std::{process::Command, thread, time::Duration};

const CURVES: [CurveId; 2] = [CurveId::Ecdlp36, CurveId::Ss36];
const ORIGIN: &str = "https://ecdlp.live";
const DRAND_HOSTS: [&str; 2] = ["drand.cloudflare.com", "api.drand.sh"];

#[derive(clap::Args)]
pub struct Args {
    /// Competitor handle; never inferred from a saved profile
    #[arg(long, value_parser = crate::parse_handle)]
    handle: String,
    /// Proof and receipt directory
    #[arg(long, default_value = "record-sprint")]
    out_dir: PathBuf,
    /// CPU threads per curve, run concurrently
    #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u16).range(1..=32))]
    threads: u16,
    /// Conservative time reserved for the POST to reach the site
    #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u64).range(1..=1000))]
    network_margin_ms: u64,
    /// Offline rehearsal with a signed beacon; never contacts or submits to the site
    #[arg(long)]
    dry_run_beacon: Option<PathBuf>,
    /// Check live all-time records and workstation clock without solving or submitting
    #[arg(long, conflicts_with = "dry_run_beacon")]
    check_readiness: bool,
}

#[derive(Serialize)]
struct Outcome {
    curve: String,
    round: u64,
    record_ms: Option<u64>,
    local_ready_ms: Option<i64>,
    proof: Option<String>,
    status: String,
    receipt: Option<serde_json::Value>,
    error: Option<String>,
}

fn midnight(date: NaiveDate) -> Result<DateTime<Utc>> {
    Ok(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).ok_or("invalid UTC date")?))
}

fn wait_until(deadline: DateTime<Utc>) {
    loop {
        let remaining = (deadline - Utc::now()).num_milliseconds();
        if remaining <= 0 {
            return;
        }
        thread::sleep(Duration::from_millis((remaining as u64).min(100)));
    }
}

fn ntp_offset_ms(server: &str) -> Result<f64> {
    let output = Command::new("w32tm")
        .args([
            "/stripchart",
            &format!("/computer:{server}"),
            "/samples:3",
            "/dataonly",
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!("NTP measurement failed for {server}").into());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut samples = Vec::new();
    for line in text.lines() {
        let Some(token) = line.split_whitespace().last() else {
            continue;
        };
        let Some(seconds) = token.strip_suffix('s') else {
            continue;
        };
        if let Ok(value) = seconds.parse::<f64>() {
            if value.is_finite() {
                samples.push(value * 1000.0);
            }
        }
    }
    if samples.len() != 3 {
        return Err(format!("NTP samples missing from {server}").into());
    }
    samples.sort_by(f64::total_cmp);
    Ok(samples[1])
}

fn clock_offset() -> Result<ChronoDuration> {
    // w32tm reports remote-minus-local time. Cross-check two independent
    // sources; the site itself rejects requests arriving before its anchor.
    let google = ntp_offset_ms("time.google.com")?;
    let windows = ntp_offset_ms("time.windows.com")?;
    if (google - windows).abs() > 50.0 || google.abs() > 2000.0 || windows.abs() > 2000.0 {
        return Err("time sources disagree or workstation clock is over two seconds off".into());
    }
    let offset = (google + windows) / 2.0;
    eprintln!("Workstation UTC offset: {offset:+.2} ms (remote minus local)");
    Ok(ChronoDuration::microseconds(
        (offset * 1000.0).round() as i64
    ))
}

fn records(agent: &ureq::Agent) -> Result<[u64; 2]> {
    let response = agent.get(&format!("{ORIGIN}/api/overview")).call()?;
    let data: serde_json::Value = serde_json::from_str(&read_response(response)?)?;
    let list = data["curves"]
        .as_array()
        .ok_or("invalid overview curve list")?;
    let mut output = [0u64; 2];
    for (i, curve) in CURVES.iter().enumerate() {
        output[i] = list
            .iter()
            .find(|item| item["id"] == curve.as_str())
            .ok_or("record curve missing from overview")?["allTimeRecord"]["solveMs"]
            .as_u64()
            .ok_or("all-time record missing or malformed")?;
        if output[i] == 0 || output[i] > 86_400_000 {
            return Err("invalid all-time record time".into());
        }
    }
    Ok(output)
}

fn warm(agent: &ureq::Agent, url: &str) -> std::result::Result<(), String> {
    let response = agent
        .get(url)
        .timeout(Duration::from_millis(500))
        .call()
        .map_err(|error| error.to_string())?;
    let _ = read_response(response).map_err(|error| error.to_string())?;
    Ok(())
}

fn warm_sessions(requests: Vec<(ureq::Agent, String)>, budget: Duration) -> usize {
    if budget.is_zero() {
        return 0;
    }
    let deadline = Instant::now() + budget;
    let (send, receive) = std::sync::mpsc::channel();
    for (agent, url) in requests {
        let Some(permit) = try_http_worker() else {
            eprintln!("Skipping session warmup: HTTP helper limit reached");
            continue;
        };
        let worker_send = send.clone();
        if let Err(error) = thread::Builder::new()
            .name("session-warmup".into())
            .spawn(move || {
                let _permit = permit;
                if Instant::now() < deadline {
                    let _ = worker_send.send((url.clone(), warm(&agent, &url)));
                }
            })
        {
            eprintln!("Skipping session warmup: {error}");
        }
    }
    drop(send);
    let mut warmed = 0;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match receive.recv_timeout(remaining) {
            Ok((_, Ok(()))) => warmed += 1,
            Ok((url, Err(error))) => eprintln!("Session warmup failed for {url}: {error}"),
            Err(_) => break,
        }
    }
    // Warmup is optional. Detached requests can finish or time out without
    // blocking the anchor, including DNS calls outside ureq's own timeout.
    warmed
}

fn beacon_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(3))
        .timeout_connect(Duration::from_secs(1))
        .timeout_read(Duration::from_secs(2))
        .redirects(0)
        .user_agent(concat!("ecdlp-participant/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn session_requests(
    site_agents: &[ureq::Agent; 2],
    beacon_agent: &ureq::Agent,
    round: u64,
) -> Vec<(ureq::Agent, String)> {
    let mut requests = site_agents
        .iter()
        .map(|agent| (agent.clone(), format!("{ORIGIN}/api/health")))
        .collect::<Vec<_>>();
    requests.extend(DRAND_HOSTS.map(|host| {
        (
            beacon_agent.clone(),
            format!("https://{host}/{DRAND_CHAIN_HASH}/public/{}", round - 1),
        )
    }));
    requests
}

fn make_proof(id: CurveId, beacon: &Beacon, handle: &str, threads: usize) -> Result<Proof> {
    let started = Instant::now();
    let round = beacon.round;
    let pk = derive_public_key(id, round, &randomness_bytes(&beacon.randomness)?)?;
    let sc = get_small_curve(id).ok_or("record sprint requires a 36-bit CPU curve")?;
    let qx = sc.decode_coord(&hex::decode(&pk.x_hex)?)?;
    let qy = sc.decode_coord(&hex::decode(pk.y_hex.as_ref().ok_or("missing y")?)?)?;
    let stats = solve_parallel(sc, qx, qy, threads, None, round, None);
    if sc.scalar_mul(sc.generator(), stats.scalar) != SmallPoint::Affine(qx, qy) {
        return Err("record sprint scalar failed curve verification".into());
    }
    let scalar = hex::encode(sc.encode_coord(stats.scalar));
    let signature = sign_with_scalar(id, round, handle, &scalar)?;
    let proof = Proof {
        schema: SCHEMA.into(),
        curve_id: id.as_str().into(),
        handle: handle.into(),
        beacon: beacon.clone(),
        public_key_compressed: pk.compressed_hex,
        message: canonical_message(id, round, handle),
        signature_hex: signature,
        compute_ms: started.elapsed().as_millis() as u64,
        total_ops: stats.total_ops,
        threads,
        engine_revision: format!("{ENGINE_REVISION}+record-sprint-v1"),
    };
    verify(&proof)?;
    Ok(proof)
}

struct AttemptPlan {
    id: CurveId,
    beacon: Beacon,
    handle: String,
    threads: usize,
    record_ms: Option<u64>,
    margin_ms: u64,
    clock_adjustment: ChronoDuration,
    out_dir: PathBuf,
    agent: ureq::Agent,
}

fn attempt(plan: AttemptPlan) -> Outcome {
    let AttemptPlan {
        id,
        beacon,
        handle,
        threads,
        record_ms,
        margin_ms,
        clock_adjustment,
        out_dir,
        agent,
    } = plan;
    let mut outcome = Outcome {
        curve: id.as_str().into(),
        round: beacon.round,
        record_ms,
        local_ready_ms: None,
        proof: None,
        status: "error".into(),
        receipt: None,
        error: None,
    };
    let result = (|| -> Result<()> {
        let proof = make_proof(id, &beacon, &handle, threads)?;
        let path = out_dir.join(format!("{}-{}-{}.json", id.as_str(), beacon.round, handle));
        let _lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?;
        save_new(&path, &proof)?;
        outcome.proof = Some(path.display().to_string());
        outcome.local_ready_ms = Some(
            (Utc::now() + clock_adjustment).timestamp_millis()
                - midnight(date_for_daily_round(beacon.round)?)?.timestamp_millis(),
        );
        let Some(limit) = record_ms else {
            outcome.status = "dry-run-verified".into();
            return Ok(());
        };
        if outcome.local_ready_ms.unwrap_or(i64::MAX) + margin_ms as i64 >= limit as i64 {
            outcome.status = "saved-after-record-deadline".into();
            return Ok(());
        }
        // The request arrival is the official clock. Keep the verified proof
        // and any ambiguous response for recovery; never re-sign on retry.
        let anchor_confirmed =
            Utc::now() + clock_adjustment >= midnight(date_for_daily_round(beacon.round)?)?;
        match submit_receipt_at_checked(&proof, &agent, ORIGIN, anchor_confirmed) {
            Ok(receipt) => {
                outcome.status = if receipt["submission"]["solveMs"]
                    .as_u64()
                    .is_some_and(|ms| ms < limit)
                {
                    "under-prior-record"
                } else {
                    "accepted-outside-record"
                }
                .into();
                outcome.receipt = Some(receipt);
            }
            Err(error) => {
                outcome.status = "submission-unconfirmed".into();
                outcome.error = Some(error.to_string());
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        outcome.error = Some(error.to_string());
    }
    outcome
}

pub fn run(args: Args) -> Result<()> {
    if args.check_readiness {
        let offset = clock_offset()?;
        let site_agents = [http_agent(), http_agent()];
        let limits = records(&site_agents[0])?;
        let round = daily_round(Some(&(Utc::now() + offset).date_naive().to_string()))?;
        let beacon_agent = beacon_agent();
        let warmed = warm_sessions(
            session_requests(&site_agents, &beacon_agent, round),
            Duration::from_millis(500),
        );
        let verified = fetch_beacon_racing_with_agent(round, &beacon_agent)?;
        println!(
            "{}",
            serde_json::json!({"ntp_remote_minus_local_ms": offset.num_microseconds().unwrap_or(0) as f64 / 1000.0,
            "ecdlp_36_record_ms":limits[0], "ss_36_record_ms":limits[1],
            "warm_sessions_ready":warmed, "beacon_round_verified":verified.round})
        );
        return Ok(());
    }
    let date = if args.dry_run_beacon.is_some() {
        None
    } else {
        Some(Utc::now().date_naive() + ChronoDuration::days(1))
    };
    let out_dir = args
        .out_dir
        .canonicalize()
        .unwrap_or_else(|_| args.out_dir.clone());
    fs::create_dir_all(&out_dir)?;
    let _process_lock = runtime::JobLock::acquire(&out_dir.join("record-sprint.lock"))?;
    if let Some(path) = args.dry_run_beacon {
        let beacon: Beacon = serde_json::from_str(&read_bounded(&path)?)?;
        verify_beacon(&beacon)?;
        validate_daily_round(beacon.round)?;
        let jobs = thread::scope(|scope| {
            let workers = CURVES
                .into_iter()
                .map(|id| {
                    let beacon = beacon.clone();
                    let handle = args.handle.clone();
                    let directory = out_dir.clone();
                    scope.spawn(move || {
                        attempt(AttemptPlan {
                            id,
                            beacon,
                            handle,
                            threads: usize::from(args.threads),
                            record_ms: None,
                            margin_ms: args.network_margin_ms,
                            clock_adjustment: ChronoDuration::zero(),
                            out_dir: directory,
                            agent: http_agent(),
                        })
                    })
                })
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .map(|job| job.join())
                .collect::<Vec<_>>()
        });
        let jobs = jobs
            .into_iter()
            .collect::<std::thread::Result<Vec<_>>>()
            .map_err(|_| "record sprint rehearsal worker panicked")?;
        for job in &jobs {
            println!("{}", serde_json::to_string(job)?);
        }
        return if jobs.iter().all(|j| j.status == "dry-run-verified") {
            Ok(())
        } else {
            Err("record sprint rehearsal failed".into())
        };
    }
    let date = date.expect("live sprint date exists");
    let deadline = midnight(date)?;
    let round = daily_round(Some(&date.to_string()))?;
    eprintln!(
        "Record sprint armed for {deadline}, round {round}, handle {}",
        args.handle
    );
    prewarm_beacon_verification();
    // Keep independent submission sessions: two simultaneous POSTs must not
    // contend for the same HTTP/1.1 connection after the beacon arrives.
    let site_agents = [http_agent(), http_agent()];
    let beacon_agent = beacon_agent();
    wait_until(deadline - ChronoDuration::seconds(30));
    let adjustment = clock_offset()?;
    wait_until(deadline - ChronoDuration::seconds(5) - adjustment);
    let limits = records(&site_agents[0])?;
    eprintln!(
        "All-time records: ECDLP-36 {} ms; SS-36 {} ms",
        limits[0], limits[1]
    );
    wait_until(deadline - ChronoDuration::seconds(2) - adjustment);
    let warmed = warm_sessions(
        session_requests(&site_agents, &beacon_agent, round),
        Duration::from_millis(500),
    );
    eprintln!("Session warmup complete: {warmed}/4 ready; proceeding to the anchor");
    wait_until(deadline - adjustment);
    let remaining = (deadline + ChronoDuration::seconds(4) - (Utc::now() + adjustment))
        .to_std()
        .unwrap_or_default();
    let beacon = fetch_beacon_racing_with_agent_for(round, &beacon_agent, remaining)?;
    let results = thread::scope(|scope| {
        let jobs = CURVES
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                let beacon = beacon.clone();
                let handle = args.handle.clone();
                let directory = out_dir.clone();
                let agent = site_agents[i].clone();
                scope.spawn(move || {
                    attempt(AttemptPlan {
                        id,
                        beacon,
                        handle,
                        threads: usize::from(args.threads),
                        record_ms: Some(limits[i]),
                        margin_ms: args.network_margin_ms,
                        clock_adjustment: adjustment,
                        out_dir: directory,
                        agent,
                    })
                })
            })
            .collect::<Vec<_>>();
        jobs.into_iter().map(|job| job.join()).collect::<Vec<_>>()
    });
    let mut failed = false;
    for result in results {
        let outcome = result.map_err(|_| "record sprint worker panicked")?;
        failed |= outcome.status == "error" || outcome.status == "submission-unconfirmed";
        println!("{}", serde_json::to_string(&outcome)?);
        let file = out_dir.join(format!(
            "{}-{}-{}-outcome.json",
            outcome.curve, round, args.handle
        ));
        runtime::atomic_json(&file, &outcome)?;
    }
    if failed {
        Err("record sprint has an error; inspect saved outcomes".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::test_network;

    #[test]
    fn warmup_failure_does_not_discard_a_healthy_session() {
        let (bad, bad_server) = test_network::serve(vec![(503, "{}".into())]);
        let (good, good_server) = test_network::serve(vec![(200, "{}".into())]);
        let count = warm_sessions(
            vec![(http_agent(), bad), (http_agent(), good)],
            Duration::from_millis(500),
        );
        assert_eq!(count, 1);
        bad_server.join().unwrap();
        good_server.join().unwrap();
    }

    #[test]
    fn warmup_deadline_does_not_wait_for_blocked_dns() {
        let (agent, entered, release) = test_network::blocked_dns();
        let started = Instant::now();
        assert_eq!(
            warm_sessions(
                vec![(agent, "http://blocked.invalid/".into())],
                Duration::from_millis(250),
            ),
            0
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        entered.recv_timeout(Duration::from_secs(1)).unwrap();
        let _ = release.send(());
    }
}
