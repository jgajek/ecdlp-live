//! A small-curve midnight attempt with explicit all-time-record deadlines.
//! Solves are local and proofs are durable before any optional submission.
use super::*;
use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, TimeZone, Utc};
use std::{process::Command, thread, time::Duration};

const CURVES: [CurveId; 2] = [CurveId::Ecdlp36, CurveId::Ss36];
const CUDA_CURVES: [CurveId; 4] = [
    CurveId::Ecdlp36,
    CurveId::Ss36,
    CurveId::Ecdlp52,
    CurveId::Ss52,
];
const CUDA_PRECOMP_64_CURVES: [CurveId; 1] = [CurveId::Ecdlp64];
const CUDA_PRECOMP_68_CURVES: [CurveId; 1] = [CurveId::Ss68];
const CUDA_PRECOMP_80_CURVES: [CurveId; 1] = [CurveId::Ecdlp80];
const ORIGIN: &str = "https://ecdlp.live";
const BEACON_PREFETCH_MS: i64 = 500;
const BEACON_MIRROR_LEAD_MS: i64 = 150;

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
    /// Offline rehearsal with a signed beacon; never contacts or submits to the site
    #[arg(long, num_args=1..)]
    dry_run_beacon: Vec<PathBuf>,
    /// Add prepared CUDA attempts on the two 52-bit curves (about 6 GiB VRAM)
    #[arg(long, conflicts_with = "cuda_small_curves")]
    cuda_52: bool,
    /// Use prepared CUDA for all four 36/52-bit curves (about 6 GiB VRAM)
    #[arg(long, conflicts_with = "cuda_52")]
    cuda_small_curves: bool,
    /// Baby-table exponent for the two 52-bit curves; 26 roughly halves their VRAM use
    #[arg(long, value_parser=clap::value_parser!(u32).range(8..=28))]
    cuda_52_baby_bits: Option<u32>,
    /// Precompute the fixed generator for an ECDLP-64 record attempt (about 12 GiB VRAM at 2^29)
    #[arg(long, conflicts_with_all = ["cuda_52", "cuda_small_curves", "cuda_precomputed_68", "cuda_precomputed_80"])]
    cuda_precomputed_64: bool,
    /// Precompute the fixed generator for an SS-68 attempt (about 1.5 GiB VRAM at 2^26)
    #[arg(long, conflicts_with_all = ["cuda_52", "cuda_small_curves", "cuda_precomputed_64", "cuda_precomputed_80"])]
    cuda_precomputed_68: bool,
    /// Preload a verified ECDLP-80 public table before the midnight beacon
    #[arg(long, conflicts_with_all = ["cuda_52", "cuda_small_curves", "cuda_precomputed_64", "cuda_precomputed_68"])]
    cuda_precomputed_80: bool,
    /// Public endpoint exponent; defaults to 29 for ECDLP-64/80 and 26 for SS-68
    #[arg(long, value_parser=clap::value_parser!(u32).range(8..=29))]
    precomp_table_bits: Option<u32>,
    /// Reuse a verified public table; required for ECDLP-80 prearming
    #[arg(long)]
    precomp_table_cache: Option<PathBuf>,
    /// Public-table occupancy; defaults to 75% for ECDLP-80 and 50% otherwise
    #[arg(long, value_parser=clap::value_parser!(u32).range(50..=75))]
    precomp_table_fill_percent: Option<u32>,
    /// CUDA device index for opt-in GPU attempts
    #[arg(long, default_value_t = 0)]
    device: usize,
    #[arg(long,default_value_t=32768,value_parser=clap::value_parser!(u32).range(128..=131072))]
    gpu_threads: u32,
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
    backend: String,
    preparation_seconds: f64,
    beacon_elapsed_seconds: Option<f64>,
    post_beacon_proof_seconds: Option<f64>,
    online_elapsed_seconds: Option<f64>,
    submission_elapsed_seconds: Option<f64>,
}

enum Solver {
    Cpu,
    #[cfg(feature = "cuda")]
    Cuda(Box<cuda::bsgs::Prepared>),
    #[cfg(feature = "cuda")]
    Precomputed(Box<cuda::precomp::Prepared>),
}
impl Solver {
    fn name(&self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            #[cfg(feature = "cuda")]
            Self::Cuda(_) => "cuda-bsgs",
            #[cfg(feature = "cuda")]
            Self::Precomputed(_) => "cuda-precomputed",
        }
    }
}
fn selected_curves(args: &Args) -> &'static [CurveId] {
    if args.cuda_precomputed_64 {
        &CUDA_PRECOMP_64_CURVES
    } else if args.cuda_precomputed_68 {
        &CUDA_PRECOMP_68_CURVES
    } else if args.cuda_precomputed_80 {
        &CUDA_PRECOMP_80_CURVES
    } else if args.cuda_52 || args.cuda_small_curves {
        &CUDA_CURVES
    } else {
        &CURVES
    }
}
fn prepare(args: &Args, ids: &[CurveId]) -> Result<Vec<Solver>> {
    if args.cuda_52
        || args.cuda_small_curves
        || args.cuda_precomputed_64
        || args.cuda_precomputed_68
        || args.cuda_precomputed_80
    {
        require_cuda()?;
    }
    prewarm_beacon_verification();
    let mut solvers = ids
        .iter()
        .map(|&id| {
            if args.cuda_precomputed_64 || args.cuda_precomputed_68 || args.cuda_precomputed_80 {
                #[cfg(feature = "cuda")]
                {
                    return Ok(Solver::Precomputed(Box::new(
                        cuda::precomp::Prepared::new_with_cache(
                            id,
                            args.device,
                            cuda::precomp::TableGeometry {
                                bits: Some(
                                    args.precomp_table_bits.unwrap_or(if id == CurveId::Ss68 {
                                        26
                                    } else {
                                        29
                                    }),
                                ),
                                dp: Some(if id == CurveId::Ss68 {
                                    8
                                } else if id == CurveId::Ecdlp80 {
                                    12
                                } else {
                                    9
                                }),
                                fill_percent: args
                                    .precomp_table_fill_percent
                                    .unwrap_or(if id == CurveId::Ecdlp80 { 75 } else { 50 }),
                            },
                            args.gpu_threads,
                            Duration::from_secs(900),
                            args.precomp_table_cache.as_deref(),
                        )?,
                    )));
                }
                #[cfg(not(feature = "cuda"))]
                {
                    return Err("record GPU attempts require the CUDA build".into());
                }
            }
            if args.cuda_small_curves
                || (args.cuda_52 && matches!(id, CurveId::Ecdlp52 | CurveId::Ss52))
            {
                #[cfg(feature = "cuda")]
                {
                    return Ok(Solver::Cuda(Box::new(cuda::bsgs::Prepared::new(
                        id,
                        args.device,
                        if matches!(id, CurveId::Ecdlp52 | CurveId::Ss52) {
                            args.cuda_52_baby_bits
                        } else {
                            None
                        },
                        args.gpu_threads,
                    )?)));
                }
                #[cfg(not(feature = "cuda"))]
                {
                    return Err("record GPU attempts require the CUDA build".into());
                }
            }
            Ok(Solver::Cpu)
        })
        .collect::<Result<Vec<_>>>()?;
    warm_solvers(&mut solvers)?;
    Ok(solvers)
}
fn warm_solvers(solvers: &mut [Solver]) -> Result<()> {
    for solver in solvers {
        match solver {
            Solver::Cpu => {}
            #[cfg(feature = "cuda")]
            Solver::Cuda(prepared) => prepared.prewarm()?,
            #[cfg(feature = "cuda")]
            Solver::Precomputed(prepared) => prepared.prewarm()?,
        }
    }
    Ok(())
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

fn records(agent: &ureq::Agent, ids: &[CurveId], timeout: Duration) -> Result<Vec<u64>> {
    let response = agent
        .get(&format!("{ORIGIN}/api/overview"))
        .timeout(timeout)
        .call()?;
    let data: serde_json::Value = serde_json::from_str(&read_response(response)?)?;
    let list = data["curves"]
        .as_array()
        .ok_or("invalid overview curve list")?;
    let mut output = vec![0u64; ids.len()];
    for (i, curve) in ids.iter().enumerate() {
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

/// Fetch the records on a detached helper and wait at most `budget`. The
/// per-request timeout alone does not bound DNS or TCP connect, which use the
/// agent's own (much longer) limits.
fn records_within(agent: &ureq::Agent, ids: &[CurveId], budget: Duration) -> Result<Vec<u64>> {
    if budget.is_zero() {
        return Err("no time left to fetch all-time records".into());
    }
    let Some(permit) = try_http_worker() else {
        return Err("HTTP helper limit reached".into());
    };
    let (send, receive) = std::sync::mpsc::channel();
    let (agent, ids) = (agent.clone(), ids.to_vec());
    thread::Builder::new()
        .name("record-refresh".into())
        .spawn(move || {
            let _permit = permit;
            let _ = send.send(records(&agent, &ids, budget).map_err(|error| error.to_string()));
        })?;
    match receive.recv_timeout(budget) {
        Ok(result) => result.map_err(Into::into),
        Err(_) => Err(format!("no response within {} ms", budget.as_millis()).into()),
    }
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
    site_agents: &[ureq::Agent],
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
    requests.push((
        beacon_agent.clone(),
        crate::protocol::drand_v2_round_url(round - 1),
    ));
    requests.push((
        beacon_agent.clone(),
        crate::protocol::SITE_BEACON_URL.into(),
    ));
    requests
}

fn make_proof(
    id: CurveId,
    beacon: &Beacon,
    handle: &str,
    threads: usize,
    solver: &mut Solver,
) -> Result<VerifiedProof> {
    let started = Instant::now();
    let round = beacon.round;
    let pk = derive_public_key(id, round, &randomness_bytes(&beacon.randomness)?)?;
    let (scalar, total_ops, threads, engine) = match solver {
        Solver::Cpu => {
            let sc = get_small_curve(id).ok_or("record sprint requires a small CPU curve")?;
            let qx = sc.decode_coord(&hex::decode(&pk.x_hex)?)?;
            let qy = sc.decode_coord(&hex::decode(pk.y_hex.as_ref().ok_or("missing y")?)?)?;
            let stats = solve_parallel(sc, qx, qy, threads, None, round, None);
            if sc.scalar_mul(sc.generator(), stats.scalar) != SmallPoint::Affine(qx, qy) {
                return Err("record sprint scalar failed curve verification".into());
            }
            (
                hex::encode(sc.encode_coord(stats.scalar)),
                stats.total_ops,
                threads,
                "record-sprint-v1",
            )
        }
        #[cfg(feature = "cuda")]
        Solver::Cuda(prepared) => {
            let target = general::Group::for_curve(id).target(&pk)?;
            let scalar = prepared.solve(&target)?;
            let width = id.spec().sig_bytes;
            (
                format!("{:0>width$}", scalar.to_str_radix(16)),
                prepared.last_operations(),
                prepared.threads(),
                "record-sprint-cuda-bsgs-v1",
            )
        }
        #[cfg(feature = "cuda")]
        Solver::Precomputed(prepared) => {
            let target = general::Group::for_curve(id).target(&pk)?;
            let budget = if id == CurveId::Ecdlp80 { 1800 } else { 5 };
            let scalar = prepared.solve(&target, Duration::from_secs(budget))?;
            let width = id.spec().sig_bytes;
            (
                format!("{:0>width$}", scalar.to_str_radix(16)),
                0,
                prepared.threads(),
                "record-sprint-cuda-precomputed-v1",
            )
        }
    };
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
        total_ops,
        threads,
        engine_revision: format!("{ENGINE_REVISION}+{engine}"),
    };
    VerifiedProof::new(proof)
}

struct AttemptPlan {
    id: CurveId,
    beacon: Beacon,
    handle: String,
    threads: usize,
    record_ms: Option<u64>,
    live: bool,
    clock_adjustment: ChronoDuration,
    out_dir: PathBuf,
    agent: ureq::Agent,
    online_started: Instant,
    post_beacon_started: Instant,
    beacon_elapsed_seconds: f64,
    preparation_seconds: f64,
}

fn attempt(plan: AttemptPlan, solver: &mut Solver) -> Outcome {
    let AttemptPlan {
        id,
        beacon,
        handle,
        threads,
        record_ms,
        live,
        clock_adjustment,
        out_dir,
        agent,
        online_started,
        post_beacon_started,
        beacon_elapsed_seconds,
        preparation_seconds,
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
        backend: solver.name().into(),
        preparation_seconds,
        beacon_elapsed_seconds: Some(beacon_elapsed_seconds),
        post_beacon_proof_seconds: None,
        online_elapsed_seconds: None,
        submission_elapsed_seconds: None,
    };
    let result = (|| -> Result<()> {
        let path = out_dir.join(format!("{}-{}-{}.json", id.as_str(), beacon.round, handle));
        // Reserve the same proof path used by the daily runner before the
        // potentially long ECDLP-80 search, so it cannot launch a duplicate.
        let _lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?;
        if path.exists() {
            return Err("proof already exists; preserving the earlier result".into());
        }
        let verified = make_proof(id, &beacon, &handle, threads, solver)?;
        let proof = verified.proof();
        save_new(&path, proof)?;
        outcome.proof = Some(path.display().to_string());
        outcome.post_beacon_proof_seconds = Some(post_beacon_started.elapsed().as_secs_f64());
        outcome.online_elapsed_seconds = Some(
            Instant::now()
                .saturating_duration_since(online_started)
                .as_secs_f64(),
        );
        outcome.local_ready_ms = Some(
            (Utc::now() + clock_adjustment).timestamp_millis()
                - midnight(date_for_daily_round(beacon.round)?)?.timestamp_millis(),
        );
        if !live {
            outcome.status = "dry-run-verified".into();
            return Ok(());
        }
        // Submit every verified live proof, even when its local ready time is
        // beyond the previous record. The site's arrival time remains the
        // official clock. Keep ambiguous responses for recovery; never re-sign.
        let anchor = midnight(date_for_daily_round(beacon.round)?)?;
        wait_until(anchor - clock_adjustment);
        let wait_limit = Instant::now() + Duration::from_secs(2);
        while Utc::now() + clock_adjustment < anchor && Instant::now() < wait_limit {
            thread::yield_now();
        }
        let anchor_confirmed = Utc::now() + clock_adjustment >= anchor;
        let submission_started = Instant::now();
        let submission = post_after_anchor(&verified, &agent, ORIGIN, anchor_confirmed);
        outcome.submission_elapsed_seconds =
            anchor_confirmed.then(|| submission_started.elapsed().as_secs_f64());
        match submission {
            Ok(receipt) => {
                outcome.status = match record_ms {
                    Some(limit)
                        if receipt["submission"]["solveMs"]
                            .as_u64()
                            .is_some_and(|ms| ms < limit) =>
                    {
                        "under-prior-record"
                    }
                    Some(_) => "accepted-outside-record",
                    None => "accepted-without-record-snapshot",
                }
                .into();
                outcome.receipt = Some(receipt);
            }
            Err(error) => {
                outcome.status = if anchor_confirmed {
                    "submission-unconfirmed"
                } else {
                    "saved-before-anchor"
                }
                .into();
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

fn post_after_anchor(
    verified: &VerifiedProof,
    agent: &ureq::Agent,
    origin: &str,
    anchor_confirmed: bool,
) -> Result<serde_json::Value> {
    if !anchor_confirmed {
        return Err("clock-adjusted anchor was not confirmed; verified proof remains saved".into());
    }
    post_verified_receipt_at_checked(verified, agent, origin, true)
}

struct BatchPlan<'a> {
    args: &'a Args,
    ids: &'a [CurveId],
    beacon: &'a Beacon,
    directory: &'a Path,
    agents: &'a [ureq::Agent],
    limits: Option<&'a [u64]>,
    adjustment: ChronoDuration,
    online_started: Instant,
    post_beacon_started: Instant,
    beacon_elapsed_seconds: f64,
    preparation_seconds: f64,
}
fn run_batch(batch: BatchPlan<'_>, solvers: &mut [Solver]) -> Result<Vec<Outcome>> {
    if batch.ids.len() != solvers.len()
        || batch.agents.len() != solvers.len()
        || batch
            .limits
            .is_some_and(|limits| limits.len() != solvers.len())
    {
        return Err("record batch geometry mismatch".into());
    }
    for id in batch.ids {
        let stem = format!(
            "{}-{}-{}",
            id.as_str(),
            batch.beacon.round,
            batch.args.handle
        );
        if batch.directory.join(format!("{stem}.json")).exists()
            || batch
                .directory
                .join(format!("{stem}-outcome.json"))
                .exists()
        {
            return Err("record proof or outcome already exists; keep it and choose a fresh output directory".into());
        }
    }
    thread::scope(|scope| {
        batch
            .ids
            .iter()
            .copied()
            .zip(solvers.iter_mut())
            .enumerate()
            .map(|(i, (id, solver))| {
                let plan = AttemptPlan {
                    id,
                    beacon: batch.beacon.clone(),
                    handle: batch.args.handle.clone(),
                    threads: usize::from(batch.args.threads),
                    record_ms: batch
                        .limits
                        .map(|limits| limits[i])
                        .filter(|limit| *limit > 0),
                    live: batch.limits.is_some(),
                    clock_adjustment: batch.adjustment,
                    out_dir: batch.directory.to_path_buf(),
                    agent: batch.agents[i].clone(),
                    online_started: batch.online_started,
                    post_beacon_started: batch.post_beacon_started,
                    beacon_elapsed_seconds: batch.beacon_elapsed_seconds,
                    preparation_seconds: batch.preparation_seconds,
                };
                scope.spawn(move || attempt(plan, solver))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|job| job.join())
            .collect::<std::thread::Result<Vec<_>>>()
    })
    .map_err(|_| "record sprint worker panicked".into())
}
fn save_outcomes(args: &Args, directory: &Path, outcomes: &[Outcome]) -> Result<bool> {
    let mut failed = false;
    for outcome in outcomes {
        failed |= outcome.status == "error"
            || outcome.status == "submission-unconfirmed"
            || outcome.status == "saved-before-anchor";
        println!("{}", serde_json::to_string(outcome)?);
        let file = directory.join(format!(
            "{}-{}-{}-outcome.json",
            outcome.curve, outcome.round, args.handle
        ));
        runtime::atomic_json(&file, outcome)?;
    }
    Ok(failed)
}
pub fn run(args: Args) -> Result<()> {
    if args.cuda_52_baby_bits.is_some() && !(args.cuda_52 || args.cuda_small_curves) {
        return Err("--cuda-52-baby-bits requires --cuda-52 or --cuda-small-curves".into());
    }
    let prepared_mode =
        args.cuda_precomputed_64 || args.cuda_precomputed_68 || args.cuda_precomputed_80;
    if (args.precomp_table_bits.is_some()
        || args.precomp_table_cache.is_some()
        || args.precomp_table_fill_percent.is_some())
        && !prepared_mode
    {
        return Err("--precomp-table-* requires a prepared CUDA mode".into());
    }
    if args.cuda_precomputed_80
        && !args
            .precomp_table_cache
            .as_ref()
            .is_some_and(|path| path.is_file())
    {
        return Err("ECDLP-80 sprint needs an existing public table cache".into());
    }
    let ids = selected_curves(&args);
    if args.cuda_52
        || args.cuda_small_curves
        || args.cuda_precomputed_64
        || args.cuda_precomputed_68
        || args.cuda_precomputed_80
    {
        require_cuda()?;
    }
    if args.check_readiness {
        let offset = clock_offset()?;
        let site_agents = ids.iter().map(|_| http_agent()).collect::<Vec<_>>();
        let limits = records(&site_agents[0], ids, Duration::from_secs(30))?;
        let round = daily_round(Some(&(Utc::now() + offset).date_naive().to_string()))?;
        crate::protocol::prewarm_beacon_round(round);
        let beacon_agent = beacon_agent();
        let warmed = warm_sessions(
            session_requests(&site_agents, &beacon_agent, round),
            Duration::from_millis(500),
        );
        let verified = fetch_beacon_racing_with_agent(round, &beacon_agent)?;
        let preparation = Instant::now();
        let solvers = prepare(&args, ids)?;
        let preparation_seconds = preparation.elapsed().as_secs_f64();
        let all_records = ids
            .iter()
            .zip(&limits)
            .map(|(id, limit)| (id.as_str(), *limit))
            .collect::<std::collections::BTreeMap<_, _>>();
        println!(
            "{}",
            serde_json::json!({
                "ntp_remote_minus_local_ms":offset.num_microseconds().unwrap_or(0) as f64/1000.0,
                "records":all_records,
                "warm_sessions_ready":warmed,"beacon_round_verified":verified.round,
                "prepared_backends":solvers.iter().map(Solver::name).collect::<Vec<_>>(),
                "preparation_seconds":preparation_seconds,
            })
        );
        return Ok(());
    }
    let date = if args.dry_run_beacon.is_empty() {
        Some(Utc::now().date_naive() + ChronoDuration::days(1))
    } else {
        None
    };
    let out_dir = args
        .out_dir
        .canonicalize()
        .unwrap_or_else(|_| args.out_dir.clone());
    fs::create_dir_all(&out_dir)?;
    let _process_lock = runtime::JobLock::acquire(&out_dir.join("record-sprint.lock"))?;
    let preparation = Instant::now();
    let mut solvers = prepare(&args, ids)?;
    let preparation_seconds = preparation.elapsed().as_secs_f64();
    eprintln!(
        "Public parameter preparation complete in {preparation_seconds:.3}s: {}",
        solvers
            .iter()
            .map(Solver::name)
            .collect::<Vec<_>>()
            .join(", ")
    );
    // Independent sessions keep concurrent POSTs from contending for one TLS
    // connection. Rehearsals construct agents without making network requests.
    let site_agents = ids.iter().map(|_| http_agent()).collect::<Vec<_>>();
    if !args.dry_run_beacon.is_empty() {
        for path in &args.dry_run_beacon {
            // This contiguous interval includes reading and verifying the
            // original beacon, deriving Q, search, signing and durable proof IO.
            let online_started = Instant::now();
            let beacon: Beacon = serde_json::from_str(&read_bounded(path)?)?;
            verify_beacon(&beacon)?;
            validate_daily_round(beacon.round)?;
            let post_beacon_started = Instant::now();
            let outcomes = run_batch(
                BatchPlan {
                    args: &args,
                    ids,
                    beacon: &beacon,
                    directory: &out_dir,
                    agents: &site_agents,
                    limits: None,
                    adjustment: ChronoDuration::zero(),
                    online_started,
                    post_beacon_started,
                    beacon_elapsed_seconds: post_beacon_started
                        .duration_since(online_started)
                        .as_secs_f64(),
                    preparation_seconds,
                },
                &mut solvers,
            )?;
            if save_outcomes(&args, &out_dir, &outcomes)?
                || outcomes
                    .iter()
                    .any(|outcome| outcome.status != "dry-run-verified")
            {
                return Err("record sprint rehearsal failed".into());
            }
        }
        return Ok(());
    }
    let date = date.expect("live sprint date exists");
    let deadline = midnight(date)?;
    let round = daily_round(Some(&date.to_string()))?;
    crate::protocol::prewarm_beacon_round(round);
    eprintln!(
        "Record sprint armed for {deadline}, round {round}, handle {}",
        args.handle
    );
    let beacon_agent = beacon_agent();
    // Fetch the records when armed, without eating into the T-30 s schedule,
    // then refresh them close to the anchor under a hard 1.5 s bound so a slow
    // response cannot delay the attempt. Records only change in the seconds
    // after a daily anchor, so the armed values remain current as a fallback.
    let armed_budget = (deadline - ChronoDuration::seconds(30) - Utc::now())
        .to_std()
        .unwrap_or_default()
        .min(Duration::from_secs(10));
    let armed_limits = records_within(&site_agents[0], ids, armed_budget)
        .map_err(|error| {
            eprintln!("All-time records unavailable when armed; retrying at T-5 s: {error}")
        })
        .ok();
    wait_until(deadline - ChronoDuration::seconds(30));
    let adjustment = clock_offset()?;
    wait_until(deadline - ChronoDuration::seconds(10) - adjustment);
    warm_solvers(&mut solvers)?;
    wait_until(deadline - ChronoDuration::seconds(5) - adjustment);
    let limits = match (
        records_within(&site_agents[0], ids, Duration::from_millis(1500)),
        armed_limits,
    ) {
        (Ok(limits), _) => limits,
        (Err(error), Some(armed)) => {
            eprintln!(
                "All-time record refresh failed; using the values fetched when armed: {error}"
            );
            armed
        }
        (Err(error), None) => {
            eprintln!(
                "All-time records unavailable; still submitting verified live proofs: {error}"
            );
            vec![0; ids.len()]
        }
    };
    for (id, limit) in ids.iter().zip(&limits) {
        if *limit == 0 {
            eprintln!("All-time record {}: unavailable", id.as_str());
        } else {
            eprintln!("All-time record {}: {limit} ms", id.as_str());
        }
    }
    wait_until(deadline - ChronoDuration::seconds(2) - adjustment);
    let requests = session_requests(&site_agents, &beacon_agent, round);
    let session_count = requests.len();
    let warmed = warm_sessions(requests, Duration::from_millis(500));
    eprintln!("Session warmup complete: {warmed}/{session_count} ready; proceeding to the anchor");
    let final_warmup_lead_ms = if prepared_mode { 1000 } else { 750 };
    wait_until(deadline - ChronoDuration::milliseconds(final_warmup_lead_ms) - adjustment);
    warm_solvers(&mut solvers)?;
    // Give the official next-round long poll time to establish before the
    // anchor. Delay the rapidly polled mirrors until closer to midnight.
    wait_until(deadline - ChronoDuration::milliseconds(BEACON_PREFETCH_MS) - adjustment);
    let capture = Instant::now();
    let until_anchor = (deadline - (Utc::now() + adjustment))
        .num_microseconds()
        .ok_or("anchor interval overflow")?;
    let online_started = if until_anchor >= 0 {
        capture + Duration::from_micros(until_anchor as u64)
    } else {
        capture - Duration::from_micros(until_anchor.unsigned_abs())
    };
    let remaining = (deadline + ChronoDuration::seconds(4) - (Utc::now() + adjustment))
        .to_std()
        .unwrap_or_default();
    let mirror_delay = Duration::from_micros(
        until_anchor
            .saturating_sub(BEACON_MIRROR_LEAD_MS * 1000)
            .max(0) as u64,
    );
    let beacon = fetch_beacon_racing_with_agent_for_staggered(
        round,
        &beacon_agent,
        remaining,
        mirror_delay,
    )?;
    let post_beacon_started = Instant::now();
    let outcomes = run_batch(
        BatchPlan {
            args: &args,
            ids,
            beacon: &beacon,
            directory: &out_dir,
            agents: &site_agents,
            limits: Some(&limits),
            adjustment,
            online_started,
            post_beacon_started,
            beacon_elapsed_seconds: post_beacon_started
                .saturating_duration_since(online_started)
                .as_secs_f64(),
            preparation_seconds,
        },
        &mut solvers,
    )?;
    if save_outcomes(&args, &out_dir, &outcomes)? {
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
    fn unconfirmed_corrected_anchor_never_attempts_submission() {
        let verified = VerifiedProof::new(crate::tests::fixture()).unwrap();
        let error =
            post_after_anchor(&verified, &http_agent(), "http://127.0.0.1:1", false).unwrap_err();
        assert!(error.to_string().contains("anchor was not confirmed"));
    }
    #[test]
    fn sprint_reserves_proof_before_search_when_daily_runner_owns_it() {
        let proof = crate::tests::fixture();
        let dir =
            std::env::temp_dir().join(format!("ecdlp-sprint-locked-proof-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!(
            "{}-{}-{}.json",
            proof.curve_id, proof.beacon.round, proof.handle
        ));
        let lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&path)).unwrap();
        let mut solver = Solver::Cpu;
        let outcome = attempt(
            AttemptPlan {
                id: CurveId::Ecdlp36,
                beacon: proof.beacon,
                handle: proof.handle,
                threads: 1,
                record_ms: None,
                live: false,
                clock_adjustment: ChronoDuration::zero(),
                out_dir: dir.clone(),
                agent: http_agent(),
                online_started: Instant::now(),
                post_beacon_started: Instant::now(),
                beacon_elapsed_seconds: 0.0,
                preparation_seconds: 0.0,
            },
            &mut solver,
        );
        assert_eq!(outcome.status, "error");
        assert!(outcome.error.unwrap().contains("another process owns"));
        assert!(!path.exists());
        drop(lock);
        std::fs::remove_file(runtime::proof_lock_path(&path)).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    fn parse_args(extra: &[&str]) -> Args {
        use clap::Parser;
        let cli = crate::Cli::try_parse_from(
            ["ecdlp", "record-sprint", "--handle", "TEST"]
                .into_iter()
                .chain(extra.iter().copied()),
        )
        .unwrap();
        let crate::Command::RecordSprint(args) = cli.command else {
            panic!("wrong parsed command")
        };
        args
    }
    #[test]
    fn gpu_modes_are_explicit_and_offline_series_remains_non_submitting() {
        use clap::Parser;
        assert_eq!(selected_curves(&parse_args(&[])), &CURVES);
        let mixed = parse_args(&["--cuda-52", "--dry-run-beacon", "a.json", "b.json"]);
        assert_eq!(selected_curves(&mixed), &CUDA_CURVES);
        assert_eq!(mixed.dry_run_beacon.len(), 2);
        assert_eq!(
            selected_curves(&parse_args(&["--cuda-small-curves"])),
            &CUDA_CURVES
        );
        assert_eq!(
            selected_curves(&parse_args(&["--cuda-precomputed-64"])),
            &CUDA_PRECOMP_64_CURVES
        );
        assert_eq!(
            selected_curves(&parse_args(&["--cuda-precomputed-68"])),
            &CUDA_PRECOMP_68_CURVES
        );
        assert_eq!(
            selected_curves(&parse_args(&["--cuda-precomputed-80"])),
            &CUDA_PRECOMP_80_CURVES
        );
        assert_eq!(
            parse_args(&["--cuda-precomputed-68"]).precomp_table_bits,
            None
        );
        assert_eq!(
            parse_args(&["--cuda-precomputed-64", "--precomp-table-bits", "28"]).precomp_table_bits,
            Some(28)
        );
        assert_eq!(
            parse_args(&["--cuda-small-curves", "--cuda-52-baby-bits", "26"]).cuda_52_baby_bits,
            Some(26)
        );
        assert!(run(parse_args(&["--cuda-52-baby-bits", "26"])).is_err());
        assert!(crate::Cli::try_parse_from([
            "ecdlp",
            "record-sprint",
            "--handle",
            "TEST",
            "--cuda-52-baby-bits",
            "29"
        ])
        .is_err());
        assert!(crate::Cli::try_parse_from([
            "ecdlp",
            "record-sprint",
            "--handle",
            "TEST",
            "--cuda-52",
            "--cuda-small-curves"
        ])
        .is_err());
        assert!(crate::Cli::try_parse_from([
            "ecdlp",
            "record-sprint",
            "--handle",
            "TEST",
            "--cuda-precomputed-64",
            "--cuda-precomputed-68"
        ])
        .is_err());
        assert!(run(parse_args(&["--precomp-table-bits", "26"])).is_err());
        assert!(run(parse_args(&["--precomp-table-cache", "missing.bin"])).is_err());
        assert!(run(parse_args(&["--precomp-table-fill-percent", "75"])).is_err());
        assert!(run(parse_args(&["--cuda-precomputed-80"])).is_err());
        assert!(crate::Cli::try_parse_from([
            "ecdlp",
            "record-sprint",
            "--handle",
            "TEST",
            "--cuda-precomputed-80",
            "--cuda-precomputed-64"
        ])
        .is_err());
        assert!(crate::Cli::try_parse_from([
            "ecdlp",
            "record-sprint",
            "--handle",
            "TEST",
            "--check-readiness",
            "--dry-run-beacon",
            "a.json"
        ])
        .is_err());
        #[cfg(not(feature = "cuda"))]
        assert!(prepare(&mixed, &CUDA_CURVES).is_err());
    }
    #[test]
    fn batch_dimensions_fail_before_any_solver_or_network_work() {
        let args = parse_args(&[]);
        let beacon = crate::tests::fixture().beacon;
        let agents = [http_agent(), http_agent()];
        let mut solvers = [Solver::Cpu];
        assert!(run_batch(
            BatchPlan {
                args: &args,
                ids: &CURVES,
                beacon: &beacon,
                directory: Path::new("unused-batch-test"),
                agents: &agents,
                limits: None,
                adjustment: ChronoDuration::zero(),
                online_started: Instant::now(),
                post_beacon_started: Instant::now(),
                beacon_elapsed_seconds: 0.0,
                preparation_seconds: 0.0
            },
            &mut solvers
        )
        .is_err());
    }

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

    #[test]
    fn record_refresh_deadline_does_not_wait_for_blocked_dns() {
        let (agent, entered, release) = test_network::blocked_dns();
        let caller = thread::spawn(move || {
            let started = Instant::now();
            let result = records_within(&agent, &CURVES, Duration::from_millis(250))
                .map_err(|error| error.to_string());
            (started.elapsed(), result)
        });
        // Observe the blocked resolver before checking the caller's deadline;
        // thread scheduling cannot race a post-timeout assertion.
        entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let (elapsed, result) = caller.join().unwrap();
        assert!(result.is_err());
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
        let _ = release.send(());
    }
}
