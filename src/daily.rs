//! Opt-in daily execution. Solvers remain native child processes with durable job state.
use crate::{protocol::*, runtime, Backend, Result};
use chrono::{DateTime, Days, NaiveDate, Utc};
use clap::{Args, Subcommand};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    thread,
    time::{Duration, Instant},
};

const SCHEMA: &str = "ecdlp-participant/daily-config/v1";
const STATE_SCHEMA: &str = "ecdlp-participant/daily-state/v1";
mod schedule;

#[derive(Subcommand)]
pub enum Command {
    /// Save an editable configuration; submission is off unless --submit is supplied
    Init(InitArgs),
    /// Generate native startup scheduling files, optionally install them
    Schedule(schedule::Args),
    /// Run now and at every UTC midnight; --once runs one round and exits
    Run(RunArgs),
    /// Retry saved verified proofs without restarting any mathematical search
    Retry {
        #[arg(long, default_value = "ecdlp-daily.json")]
        config: PathBuf,
        #[arg(long)]
        date: Option<String>,
    },
    /// Read durable state and check which jobs currently hold their process locks
    Status {
        #[arg(long, default_value = "ecdlp-daily.json")]
        config: PathBuf,
        #[arg(long)]
        date: Option<String>,
    },
}
#[derive(Args)]
pub struct InitArgs {
    #[arg(long, value_parser = crate::parse_handle)]
    handle: String,
    #[arg(long, default_value = "ecdlp-daily.json")]
    out: PathBuf,
    #[arg(long, value_delimiter = ',', default_value = "ecdlp-36,ss-36,ecdlp-52,ss-52,ecdlp-64", value_parser = crate::parse_curve)]
    curves: Vec<String>,
    #[arg(long, value_enum, default_value = "auto")]
    backend: Backend,
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..=1024))]
    threads: Option<u16>,
    #[arg(long, default_value_t = 0)]
    device: usize,
    #[arg(long, default_value_t = 3600, value_parser = clap::value_parser!(u64).range(1..=86400))]
    max_seconds: u64,
    /// Automatically submit locally verified saved proofs
    #[arg(long)]
    submit: bool,
}
#[derive(Args)]
pub struct RunArgs {
    #[arg(long, default_value = "ecdlp-daily.json")]
    config: PathBuf,
    #[arg(long)]
    once: bool,
    /// Historical date is only valid for --once
    #[arg(long, requires = "once")]
    date: Option<String>,
    /// Signed offline fixture; requires --once and --date
    #[arg(long, requires_all = ["once", "date"])]
    beacon: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema: String,
    handle: String,
    curves: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    alternate_curves: Vec<String>,
    backend: Backend,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    curve_backends: BTreeMap<String, Backend>,
    threads: Option<u16>,
    device: usize,
    gpu_threads: u32,
    max_seconds_per_curve: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    curve_max_seconds: BTreeMap<String, u64>,
    max_points: u32,
    dp_bits: Option<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    curve_dp_bits: BTreeMap<String, u32>,
    orbit: crate::native::Orbit,
    state_dir: PathBuf,
    submit: bool,
    beacon_wait_seconds: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    prepared: BTreeMap<String, PreparedJob>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    field_logs: BTreeMap<String, FieldLogJob>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cuda_orbits: BTreeMap<String, CudaOrbit>,
    #[serde(default, skip_serializing_if = "is_false")]
    cuda_p96_special: bool,
}
fn is_false(value: &bool) -> bool {
    !value
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum CudaOrbit {
    Cubic,
    Negation,
}
impl CudaOrbit {
    fn flag(self) -> &'static str {
        match self {
            Self::Cubic => "--cuda-cubic-orbit",
            Self::Negation => "--cuda-negation-orbit",
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Self::Cubic => "-cubic",
            Self::Negation => "-negation",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreparedJob {
    table_cache: PathBuf,
    table_bits: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    table_fill_percent: Option<u32>,
    dp_bits: u32,
    gpu_threads: u32,
    build_seconds: u64,
    search_seconds: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldLogJob {
    logs: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    log_extension: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    descent_directory: Option<PathBuf>,
    trials: u64,
    attempt_seconds: u64,
}
impl Config {
    fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err("unsupported daily configuration schema".into());
        }
        crate::parse_handle(&self.handle)?;
        let mut seen = HashSet::new();
        let catalog_size = ecdlp_core::curves::ALL_CURVES.len() + 3;
        if self.curves.is_empty() || self.curves.len() > catalog_size {
            return Err(format!("choose between one and {} daily curves", catalog_size).into());
        }
        for curve in &self.curves {
            crate::parse_curve(curve)?;
            let backend = self.backend_for(curve);
            if matches!(backend, Backend::Native)
                && !crate::native::supported(
                    ecdlp_core::curves::CurveId::from_str(curve).ok_or("invalid curve")?,
                )
            {
                return Err(format!("{curve} requires the auto or generic CPU backend").into());
            }
            if matches!(backend, Backend::Crandall)
                && !crate::native::crandall_supported(
                    ecdlp_core::curves::CurveId::from_str(curve).ok_or("invalid curve")?,
                )
            {
                return Err(format!("Crandall CPU does not support {curve}").into());
            }
            if matches!(
                backend,
                Backend::WordNegation | Backend::WordSeeded | Backend::WordSeededNegation
            ) && !matches!(curve.as_str(), "ecdlp-80" | "ecdlp-96")
            {
                return Err(format!("word CPU does not support {curve}").into());
            }
            if !seen.insert(curve) {
                return Err(format!("duplicate daily curve {curve}").into());
            }
            if matches!(backend, Backend::Mov)
                && !matches!(
                    curve.as_str(),
                    "ss-36"
                        | "ss-52"
                        | "ss-68"
                        | "ss-128"
                        | "ss-192"
                        | "ss-224"
                        | "ss-256"
                        | "ss-320"
                        | "ss-384"
                        | "ss-512"
                        | "ss-512-trapdoor"
                )
            {
                return Err("MOV requires supersingular curves".into());
            }
            if matches!(backend, Backend::Cuda)
                && !crate::walk96::supported(
                    ecdlp_core::curves::CurveId::from_str(curve).ok_or("invalid curve")?,
                )
            {
                return Err(format!("CUDA does not yet support {curve}").into());
            }
        }
        if !self.alternate_curves.is_empty() {
            let alternate: HashSet<_> = self.alternate_curves.iter().collect();
            if self.alternate_curves.len() != self.curves.len() || alternate != seen {
                return Err("alternate daily curves must be a permutation of curves".into());
            }
        }
        for curve in self.curve_backends.keys() {
            if !self.curves.contains(curve) {
                return Err(format!("daily backend override for unselected curve {curve}").into());
            }
        }
        if self.threads.is_some_and(|n| !(1..=1024).contains(&n))
            || !(128..=131072).contains(&self.gpu_threads)
            || !(1..=86400).contains(&self.max_seconds_per_curve)
            || !(1..=4000000).contains(&self.max_points)
            || self.dp_bits.is_some_and(|n| !(1..=30).contains(&n))
            || !(1..=3600).contains(&self.beacon_wait_seconds)
            || self.state_dir.as_os_str().is_empty()
        {
            return Err("invalid daily resource, beacon-wait or state-directory setting".into());
        }
        for (curve, seconds) in &self.curve_max_seconds {
            if !self.curves.contains(curve) || !(1..=86400).contains(seconds) {
                return Err(format!("invalid daily time budget for {curve}").into());
            }
        }
        for (curve, bits) in &self.curve_dp_bits {
            if !self.curves.contains(curve)
                || self.prepared.contains_key(curve)
                || self.field_logs.contains_key(curve)
                || !(1..=30).contains(bits)
            {
                return Err(format!("invalid daily distinguished-point bits for {curve}").into());
            }
        }
        for (curve, job) in &self.prepared {
            let id = ecdlp_core::curves::CurveId::from_str(curve)
                .ok_or("unknown prepared daily curve")?;
            if !self.curves.contains(curve)
                || !matches!(self.backend_for(curve), Backend::Cuda)
                || !crate::walk96::precomputed_supported(id)
            {
                return Err(format!("unsupported prepared daily curve {curve}").into());
            }
            if job.table_cache.as_os_str().is_empty()
                || !(8..=29).contains(&job.table_bits)
                || !job
                    .table_fill_percent
                    .is_none_or(|fill| (50..=75).contains(&fill))
                || !(1..=24).contains(&job.dp_bits)
                || !(128..=131072).contains(&job.gpu_threads)
                || !(1..=86400).contains(&job.build_seconds)
                || !(1..=86400).contains(&job.search_seconds)
                || u64::from(job.table_bits + job.dp_bits + 4)
                    >= crate::general::Group::for_curve(id).order().bits()
            {
                return Err(format!("invalid prepared daily settings for {curve}").into());
            }
        }
        for (curve, job) in &self.field_logs {
            if !self.curves.contains(curve)
                || !matches!(self.backend_for(curve), Backend::Auto)
                || !matches!(
                    curve.as_str(),
                    "ss-36" | "ss-52" | "ss-128" | "ss-192" | "ss-256"
                )
                || job.logs.as_os_str().is_empty()
                || job
                    .log_extension
                    .as_ref()
                    .is_some_and(|path| path.as_os_str().is_empty())
                || job
                    .descent_directory
                    .as_ref()
                    .is_some_and(|path| path.as_os_str().is_empty())
                || !(1..=crate::sieve::MAX_FIELD_TRIALS).contains(&job.trials)
                || !(1..=86400).contains(&job.attempt_seconds)
            {
                return Err(format!("invalid field-log daily settings for {curve}").into());
            }
        }
        for (curve, mode) in &self.cuda_orbits {
            if !self.curves.contains(curve)
                || !matches!(self.backend_for(curve), Backend::Cuda)
                || self.prepared.contains_key(curve)
                || !match mode {
                    CudaOrbit::Cubic => curve == "bn-96",
                    CudaOrbit::Negation => matches!(curve.as_str(), "ecdlp-80" | "ecdlp-96"),
                }
            {
                return Err(format!("unsupported CUDA daily orbit for {curve}").into());
            }
        }
        if self.cuda_p96_special
            && (!self.curves.iter().any(|curve| curve == "ecdlp-96")
                || !matches!(self.backend_for("ecdlp-96"), Backend::Cuda))
        {
            return Err("specialized CUDA P96 requires ECDLP-96 on the CUDA backend".into());
        }
        Ok(())
    }
    fn curves_for_date(&self, date: NaiveDate) -> &[String] {
        let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).expect("valid Unix epoch");
        let odd_utc_day = date.signed_duration_since(epoch).num_days().rem_euclid(2) == 1;
        if odd_utc_day && !self.alternate_curves.is_empty() {
            &self.alternate_curves
        } else {
            &self.curves
        }
    }
    fn backend_for(&self, curve: &str) -> Backend {
        self.curve_backends
            .get(curve)
            .copied()
            .unwrap_or(self.backend)
    }
    fn budget_seconds(&self, curve: &str) -> u64 {
        self.curve_max_seconds
            .get(curve)
            .copied()
            .unwrap_or(self.max_seconds_per_curve)
    }
    fn available_seconds(&self, curve: &str, used_ms: u64) -> u64 {
        self.budget_seconds(curve)
            .saturating_mul(1000)
            .saturating_sub(used_ms)
            / 1000
    }
    fn attempt_seconds(
        &self,
        curve: &str,
        available: u64,
        until_rollover: u64,
        historical: bool,
    ) -> u64 {
        available
            .min(if historical {
                u64::MAX
            } else {
                until_rollover.saturating_sub(2)
            })
            .min(
                self.field_logs
                    .get(curve)
                    .map_or(u64::MAX, |job| job.attempt_seconds),
            )
    }
    fn root(&self, config: &Path) -> PathBuf {
        let root = if self.state_dir.is_absolute() {
            self.state_dir.clone()
        } else {
            config.parent().unwrap().join(&self.state_dir)
        };
        root.join(&self.handle)
    }
}
fn load(path: &Path) -> Result<(Config, PathBuf)> {
    let path = path.canonicalize()?;
    let mut config: Config = serde_json::from_str(&read_bounded(&path)?)?;
    for job in config.prepared.values_mut() {
        if !job.table_cache.is_absolute() {
            job.table_cache = path
                .parent()
                .ok_or("daily config has no parent")?
                .join(&job.table_cache);
        }
    }
    for job in config.field_logs.values_mut() {
        if !job.logs.is_absolute() {
            job.logs = path
                .parent()
                .ok_or("daily config has no parent")?
                .join(&job.logs);
        }
        if let Some(directory) = &mut job.descent_directory {
            if !directory.is_absolute() {
                *directory = path
                    .parent()
                    .ok_or("daily config has no parent")?
                    .join(&directory);
            }
        }
        if let Some(extension) = &mut job.log_extension {
            if !extension.is_absolute() {
                *extension = path
                    .parent()
                    .ok_or("daily config has no parent")?
                    .join(&extension);
            }
        }
    }
    config.validate()?;
    Ok((config, path))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Status {
    Ready,
    Running,
    Stopped,
    Failed,
    Solved,
    SubmissionPending,
    Submitted,
}
#[derive(Debug, Serialize, Deserialize)]
struct Job {
    curve: String,
    status: Status,
    budget_used_ms: u64,
    attempts: u32,
    process_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attempt_started_unix_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attempt_reserved_ms: Option<u64>,
    error: Option<String>,
    receipt: Option<serde_json::Value>,
}
// Call only after the proof lock is free. Until then, an orphan solver may
// still be using its entire reservation, even if the daily parent has exited.
fn settle_abandoned_attempt(job: &mut Job, now_unix_ms: i64) -> Result<bool> {
    if job.status != Status::Running {
        return Ok(false);
    }
    let (Some(started), Some(reserved)) = (job.attempt_started_unix_ms, job.attempt_reserved_ms)
    else {
        if job.process_id.is_none() {
            // An external preloader can hold this proof lock without a daily
            // attempt. Its release must leave the normal fallback eligible.
            return Ok(false);
        }
        // Older state files lack a trustworthy start time. Retain their
        // conservative full charge rather than inventing elapsed time.
        job.status = Status::Stopped;
        job.process_id = None;
        return Ok(true);
    };
    if reserved == 0 || reserved > job.budget_used_ms {
        return Err("daily attempt reservation exceeds the charged budget".into());
    }
    // A backward clock jump cannot justify refunding time we cannot prove
    // unused. A forward jump merely retains a conservative full charge.
    let charged = if now_unix_ms >= started {
        (now_unix_ms - started) as u64
    } else {
        reserved
    }
    .min(reserved);
    job.budget_used_ms -= reserved - charged;
    job.attempt_started_unix_ms = None;
    job.attempt_reserved_ms = None;
    job.process_id = None;
    job.status = Status::Stopped;
    job.error = Some(format!(
        "daily parent exited during solve; charged {charged} ms of {reserved} ms after proof lock released"
    ));
    Ok(true)
}
#[derive(Debug, Serialize, Deserialize)]
struct State {
    schema: String,
    date: String,
    round: u64,
    handle: String,
    updated_utc: String,
    jobs: Vec<Job>,
}
impl State {
    fn load_or_new(path: &Path, config: &Config, date: NaiveDate) -> Result<Self> {
        let round = daily_round(Some(&date.to_string()))?;
        let mut state: Self = if path.exists() {
            serde_json::from_str(&read_bounded(path)?)?
        } else {
            Self {
                schema: STATE_SCHEMA.into(),
                date: date.to_string(),
                round,
                handle: config.handle.clone(),
                updated_utc: String::new(),
                jobs: Vec::new(),
            }
        };
        if state.schema != STATE_SCHEMA
            || state.date != date.to_string()
            || state.round != round
            || state.handle != config.handle
        {
            return Err("daily state identity mismatch".into());
        }
        let mut seen = HashSet::new();
        for job in &state.jobs {
            crate::parse_curve(&job.curve)?;
            if !seen.insert(&job.curve) {
                return Err("duplicate job in daily state".into());
            }
        }
        for curve in &config.curves {
            if !state.jobs.iter().any(|j| &j.curve == curve) {
                state.jobs.push(Job {
                    curve: curve.clone(),
                    status: Status::Ready,
                    budget_used_ms: 0,
                    attempts: 0,
                    process_id: None,
                    attempt_started_unix_ms: None,
                    attempt_reserved_ms: None,
                    error: None,
                    receipt: None,
                });
            }
        }
        Ok(state)
    }
    fn save(&mut self, path: &Path) -> Result<()> {
        self.updated_utc = Utc::now().to_rfc3339();
        runtime::atomic_json(path, self)
    }
}

fn next_midnight(now: DateTime<Utc>) -> Result<DateTime<Utc>> {
    Ok(now
        .date_naive()
        .checked_add_days(Days::new(1))
        .ok_or("date overflow")?
        .and_hms_opt(0, 0, 0)
        .ok_or("invalid midnight")?
        .and_utc())
}
fn proof_path(dir: &Path, curve: &str, round: u64, handle: &str) -> PathBuf {
    dir.join(format!("{curve}-{round}-{handle}.json"))
}
fn backend_name(backend: Backend) -> &'static str {
    match backend {
        Backend::Auto => "auto",
        Backend::Native => "native",
        Backend::Crandall => "crandall",
        Backend::WordNegation => "word-negation",
        Backend::WordSeeded => "word-seeded",
        Backend::WordSeededNegation => "word-seeded-negation",
        Backend::Generic => "generic",
        Backend::Mov => "mov",
        Backend::Cuda => "cuda",
    }
}
struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn error_tail(path: &Path) -> String {
    let read = || -> std::io::Result<String> {
        let mut f = File::open(path)?;
        let size = f.metadata()?.len();
        f.seek(SeekFrom::Start(size.saturating_sub(2048)))?;
        let mut bytes = Vec::new();
        f.take(2048).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).trim().into())
    };
    read().unwrap_or_else(|e| e.to_string())
}
/// A separately preloaded field-log solver owns the proof lock until its
/// durable proof is complete. Poll for a bounded period at the daily anchor so the parent
/// can submit that proof without waiting for its next 30-second idle sweep.
fn wait_for_field_log_handoff(proof: &Path, budget: Duration) -> Result<Option<runtime::JobLock>> {
    let lock_path = runtime::proof_lock_path(proof);
    let started = Instant::now();
    loop {
        if let Some(lock) = runtime::JobLock::try_acquire(&lock_path)? {
            return Ok(Some(lock));
        }
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Ok(None);
        }
        let poll = if started.elapsed() < Duration::from_secs(10) {
            Duration::from_millis(25)
        } else {
            Duration::from_millis(250)
        };
        thread::sleep(remaining.min(poll));
    }
}
pub(crate) fn obtain_beacon(round: u64, seconds: u64) -> Result<Beacon> {
    obtain_beacon_checked(round, seconds, || false)
}
pub(crate) fn obtain_beacon_checked(
    round: u64,
    seconds: u64,
    stopped: impl Fn() -> bool,
) -> Result<Beacon> {
    // Each race is capped at 4 s; keep every race and pause inside the
    // configured wait, and reuse one agent so retries keep TLS sessions warm.
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let agent = beacon_race_agent();
    loop {
        if stopped() {
            return Err("signed-beacon wait interrupted".into());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        match fetch_beacon_racing_with_agent_for(round, &agent, remaining) {
            Ok(beacon) => return Ok(beacon),
            Err(e) if Instant::now() < deadline => {
                if stopped() {
                    return Err("signed-beacon wait interrupted".into());
                }
                eprintln!("Waiting for verified beacon {round}: {e}");
                thread::sleep(
                    deadline
                        .saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(500)),
                );
            }
            Err(e) => return Err(e),
        }
    }
}

fn solver_command(
    config: &Config,
    curve: &str,
    date: NaiveDate,
    beacon: &Path,
    proof: &Path,
    checkpoint_dir: &Path,
    seconds: u64,
) -> Result<Process> {
    let mut command = Process::new(std::env::current_exe()?);
    let backend = config.backend_for(curve);
    if let Some(job) = config.field_logs.get(curve) {
        command
            .args([
                "solve",
                "--curve",
                curve,
                "--handle",
                &config.handle,
                "--date",
                &date.to_string(),
                "--backend",
                "auto",
                "--max-seconds",
                &seconds.to_string(),
                "--sieve-trials",
                &job.trials.to_string(),
            ])
            .arg("--beacon")
            .arg(beacon)
            .arg("--field-logs")
            .arg(&job.logs)
            .arg("--out")
            .arg(proof);
        if let Some(directory) = &job.descent_directory {
            command.arg("--sieve-descent").arg(directory);
        }
        if let Some(extension) = &job.log_extension {
            command.arg("--log-extension").arg(extension);
        }
        if let Some(threads) = config.threads {
            command.args(["--threads", &threads.to_string()]);
        }
    } else if let Some(job) = config.prepared.get(curve) {
        command
            .args([
                "cuda-precomputed",
                "--curve",
                curve,
                "--handle",
                &config.handle,
                "--date",
                &date.to_string(),
            ])
            .arg("--beacon")
            .arg(beacon)
            .arg("--out")
            .arg(proof)
            .args([
                "--device",
                &config.device.to_string(),
                "--gpu-threads",
                &job.gpu_threads.to_string(),
                "--table-bits",
                &job.table_bits.to_string(),
                "--dp-bits",
                &job.dp_bits.to_string(),
                "--build-seconds",
                &job.build_seconds.min(seconds).to_string(),
                "--max-seconds",
                &job.search_seconds.min(seconds).to_string(),
            ])
            .arg("--table-cache")
            .arg(&job.table_cache);
        if let Some(fill) = job.table_fill_percent {
            command.args(["--table-fill-percent", &fill.to_string()]);
        }
    } else {
        let cuda_orbit = config.cuda_orbits.get(curve).copied();
        command
            .args([
                "solve",
                "--curve",
                curve,
                "--handle",
                &config.handle,
                "--date",
                &date.to_string(),
                "--beacon",
            ])
            .arg(beacon)
            .args([
                "--backend",
                backend_name(backend),
                "--max-seconds",
                &seconds.to_string(),
                "--max-points",
                &config.max_points.to_string(),
                "--device",
                &config.device.to_string(),
                "--gpu-threads",
                &config.gpu_threads.to_string(),
                "--orbit",
                match config.orbit {
                    crate::native::Orbit::None => "none",
                    crate::native::Orbit::Negation => "negation",
                    crate::native::Orbit::Endomorphism => "endomorphism",
                },
            ])
            .arg("--out")
            .arg(proof);
        if let Some(mode) = cuda_orbit {
            command.arg(mode.flag());
        }
        if let Some(threads) = config.threads {
            command.args(["--threads", &threads.to_string()]);
        }
        if let Some(bits) = config.curve_dp_bits.get(curve).copied().or(config.dp_bits) {
            command.args(["--dp-bits", &bits.to_string()]);
        }
        // Optimized small Auto engines are bounded by the parent watchdog.
        if !matches!(backend, Backend::Auto)
            || !matches!(
                curve,
                "ecdlp-36" | "ecdlp-52" | "ecdlp-64" | "ss-36" | "ss-52"
            )
        {
            command.arg("--checkpoint").arg(checkpoint_dir.join(format!(
                "{curve}-{}-{:?}{}.checkpoint",
                backend_name(backend),
                config.orbit,
                cuda_orbit.map_or("", CudaOrbit::suffix)
            )));
        }
    }
    if config.cuda_p96_special && curve == "ecdlp-96" && matches!(backend, Backend::Cuda) {
        command.env("ECDLP_CUDA_P96_SPECIAL", "1");
    }
    Ok(command)
}

fn round(
    config: &Config,
    root: &Path,
    date: NaiveDate,
    offline: Option<&Path>,
    historical: bool,
) -> Result<bool> {
    let dir = root.join(date.to_string());
    fs::create_dir_all(&dir)?;
    let state_path = dir.join("status.json");
    let mut state = State::load_or_new(&state_path, config, date)?;
    state.save(&state_path)?;
    let beacon_path = dir.join("beacon.json");
    let beacon: Beacon = if let Some(path) = offline {
        serde_json::from_str(&read_bounded(path)?)?
    } else if beacon_path.exists() {
        serde_json::from_str(&read_bounded(&beacon_path)?)?
    } else {
        obtain_beacon(state.round, config.beacon_wait_seconds)?
    };
    if beacon.round != state.round {
        return Err("daily fixture belongs to a different round".into());
    }
    verify_beacon(&beacon)?;
    runtime::atomic_json(&beacon_path, &beacon)?;
    let mut all_successful = true;
    for curve in config.curves_for_date(date) {
        if !historical && Utc::now().date_naive() != date {
            return Ok(false);
        }
        let index = state.jobs.iter().position(|j| &j.curve == curve).unwrap();
        let proof = proof_path(&dir, curve, state.round, &config.handle);
        if config.field_logs.contains_key(curve)
            && state.jobs[index].status == Status::Stopped
            && !proof.exists()
        {
            // This target search is deterministic for a round. A completed
            // bounded attempt without a proof must not repeat the same trials.
            all_successful = false;
            continue;
        }
        if !proof.exists() {
            let probe = if !historical && config.field_logs.contains_key(curve) {
                wait_for_field_log_handoff(&proof, Duration::from_secs(60))?
            } else {
                runtime::JobLock::try_acquire(&runtime::proof_lock_path(&proof))?
            };
            let Some(probe) = probe else {
                state.jobs[index].status = Status::Running;
                all_successful = false;
                state.save(&state_path)?;
                // This profile has one CUDA device. Do not launch a later
                // CUDA curve while an orphan from an earlier curve owns it.
                if !historical && matches!(config.backend_for(curve), Backend::Cuda) {
                    return Err(format!(
                        "daily {curve} solver still holds its proof lock; waiting before the next CUDA curve"
                    )
                    .into());
                }
                continue;
            };
            if proof.exists() {
                // The external solver finished while we waited for its lock.
                // Reconcile the immutable proof below; never start a duplicate
                // deterministic target search.
                all_successful &=
                    reconcile_job(config, &mut state, index, &proof, &state_path, historical)?;
                drop(probe);
                continue;
            }
            drop(probe);
            if settle_abandoned_attempt(&mut state.jobs[index], Utc::now().timestamp_millis())? {
                state.save(&state_path)?;
                if config.field_logs.contains_key(curve) {
                    // A deterministic bounded field-log attempt may already
                    // have completed all of its trials before the parent died.
                    all_successful = false;
                    continue;
                }
            }
            let available = config.available_seconds(curve, state.jobs[index].budget_used_ms);
            if available == 0 {
                state.jobs[index].status = Status::Stopped;
                state.jobs[index].process_id = None;
                all_successful = false;
                state.save(&state_path)?;
                continue;
            }
            let until_rollover = (next_midnight(Utc::now())? - Utc::now())
                .num_seconds()
                .max(0) as u64;
            let seconds = config.attempt_seconds(curve, available, until_rollover, historical);
            if seconds == 0 {
                all_successful = false;
                continue;
            }
            let stdout = dir.join(format!("{curve}.stdout.log"));
            let stderr = dir.join(format!("{curve}.stderr.log"));
            let mut command =
                solver_command(config, curve, date, &beacon_path, &proof, &dir, seconds)?;
            command
                .stdin(Stdio::null())
                .stdout(File::options().create(true).append(true).open(&stdout)?)
                .stderr(File::options().create(true).append(true).open(&stderr)?);
            // Reserve the whole budget durably before launch. A parent crash must
            // not silently grant another full budget while an orphan is still alive.
            state.jobs[index].budget_used_ms += seconds * 1000;
            state.jobs[index].attempt_started_unix_ms = Some(Utc::now().timestamp_millis());
            state.jobs[index].attempt_reserved_ms = Some(seconds * 1000);
            state.jobs[index].attempts = state.jobs[index].attempts.saturating_add(1);
            state.jobs[index].status = Status::Running;
            state.jobs[index].error = None;
            state.save(&state_path)?;
            let started = Instant::now();
            let mut child = match command.spawn() {
                Ok(child) => OwnedChild(child),
                Err(error) => {
                    state.jobs[index].budget_used_ms -= seconds * 1000;
                    state.jobs[index].attempt_started_unix_ms = None;
                    state.jobs[index].attempt_reserved_ms = None;
                    state.jobs[index].status = Status::Failed;
                    state.jobs[index].error = Some(format!("could not start solver: {error}"));
                    state.save(&state_path)?;
                    all_successful = false;
                    continue;
                }
            };
            state.jobs[index].process_id = Some(child.0.id());
            state.save(&state_path)?;
            eprintln!(
                "Daily {date}: {curve}, {} seconds, handle {}",
                seconds, config.handle
            );
            let success = loop {
                if let Some(exit) = child.0.try_wait()? {
                    break exit.success();
                }
                if started.elapsed() >= Duration::from_secs(seconds.saturating_add(10))
                    || (!historical && Utc::now().date_naive() != date)
                {
                    child.0.kill()?;
                    child.0.wait()?;
                    break false;
                }
                thread::sleep(Duration::from_millis(100));
            };
            let spent = (started.elapsed().as_millis() as u64).min(seconds * 1000);
            state.jobs[index].budget_used_ms -= seconds * 1000 - spent;
            state.jobs[index].attempt_started_unix_ms = None;
            state.jobs[index].attempt_reserved_ms = None;
            state.jobs[index].process_id = None;
            if !proof.exists() {
                state.jobs[index].status = if success {
                    Status::Failed
                } else {
                    Status::Stopped
                };
                state.jobs[index].error = Some(error_tail(&stderr));
                all_successful = false;
                state.save(&state_path)?;
                continue;
            }
        }
        all_successful &=
            reconcile_job(config, &mut state, index, &proof, &state_path, historical)?;
    }
    Ok(all_successful)
}

fn reconcile_job(
    config: &Config,
    state: &mut State,
    index: usize,
    proof: &Path,
    state_path: &Path,
    allow_midnight: bool,
) -> Result<bool> {
    let curve = state.jobs[index].curve.clone();
    let mut successful = true;
    let verified = crate::read_proof(proof).and_then(|p| {
        crate::verify(&p)?;
        if p.handle != config.handle || p.curve_id != curve || p.beacon.round != state.round {
            return Err("daily proof identity mismatch".into());
        }
        Ok(p)
    });
    let proof = match verified {
        Ok(proof) => proof,
        Err(e) => {
            state.jobs[index].status = Status::Failed;
            state.jobs[index].error = Some(e.to_string());
            state.save(state_path)?;
            return Ok(false);
        }
    };
    if state.jobs[index].status == Status::Submitted {
        let valid = state.jobs[index]
            .receipt
            .as_ref()
            .is_some_and(|receipt| crate::validate_submission_receipt(&proof, receipt).is_ok());
        if !valid {
            state.jobs[index].status = Status::Failed;
            state.jobs[index].error =
                Some("saved submission receipt does not match this proof".into());
            state.save(state_path)?;
            return Ok(false);
        }
    }
    if config.submit
        && state.jobs[index].status != Status::Submitted
        && !allow_midnight
        && (next_midnight(Utc::now())? - Utc::now()).num_seconds() < 120
    {
        state.jobs[index].status = Status::SubmissionPending;
        state.jobs[index].error =
            Some("Submission deferred to keep the next UTC round on time".into());
        state.save(state_path)?;
        return Ok(false);
    }
    if config.submit && state.jobs[index].status != Status::Submitted {
        state.jobs[index].status = Status::SubmissionPending;
        state.save(state_path)?;
        match crate::submit_receipt(&proof) {
            Ok(receipt) => {
                println!("Accepted {curve}: {receipt}");
                state.jobs[index].receipt = Some(receipt);
                state.jobs[index].status = Status::Submitted;
                state.jobs[index].error = None;
            }
            Err(e) => {
                state.jobs[index].error = Some(e.to_string());
                successful = false;
            }
        }
    } else if state.jobs[index].status != Status::Submitted {
        state.jobs[index].status = Status::Solved;
        state.jobs[index].error = None;
    }
    state.save(state_path)?;
    Ok(successful)
}

fn reconcile_pending(
    config: &Config,
    root: &Path,
    date: Option<NaiveDate>,
    allow_midnight: bool,
) -> Result<bool> {
    let mut successful = true;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(found_date) = NaiveDate::parse_from_str(&name, "%Y-%m-%d") else {
            continue;
        };
        if date.is_some_and(|date| date != found_date) {
            continue;
        }
        let dir = entry.path();
        let state_path = dir.join("status.json");
        if !state_path.exists() {
            continue;
        }
        // Reading old rounds must not add newly configured curves to their plans.
        let mut old_config = config.clone();
        old_config.curves.clear();
        let mut state = State::load_or_new(&state_path, &old_config, found_date)?;
        for index in 0..state.jobs.len() {
            let job = &state.jobs[index];
            if !config.curves.contains(&job.curve)
                || job.status == Status::Submitted
                || (job.status == Status::Solved && !config.submit)
            {
                continue;
            }
            let proof = proof_path(&dir, &job.curve, state.round, &config.handle);
            if !proof.exists() {
                continue;
            }
            let Some(probe) = runtime::JobLock::try_acquire(&runtime::proof_lock_path(&proof))?
            else {
                successful = false;
                continue;
            };
            // The proof is immutable once its solver releases this lock. Keep it
            // during verification/submission to exclude accidental concurrent jobs.
            successful &= reconcile_job(
                config,
                &mut state,
                index,
                &proof,
                &state_path,
                allow_midnight,
            )?;
            drop(probe);
        }
    }
    Ok(successful)
}

fn abandoned_preloader(config: &Config, root: &Path, date: NaiveDate) -> Result<bool> {
    if config.field_logs.is_empty() {
        return Ok(false);
    }
    let dir = root.join(date.to_string());
    let state_path = dir.join("status.json");
    if !state_path.exists() {
        return Ok(false);
    }
    let state = State::load_or_new(&state_path, config, date)?;
    for job in &state.jobs {
        if !config.field_logs.contains_key(&job.curve)
            || job.status != Status::Running
            || job.process_id.is_some()
        {
            continue;
        }
        let proof = proof_path(&dir, &job.curve, state.round, &config.handle);
        if proof.exists() {
            continue;
        }
        if runtime::JobLock::try_acquire(&runtime::proof_lock_path(&proof))?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn run(command: Command) -> Result<()> {
    match command {
        Command::Schedule(args) => schedule::run(args),
        Command::Init(args) => {
            let curve_backends = if matches!(args.backend, Backend::Cuda) {
                args.curves
                    .iter()
                    .filter(|curve| matches!(curve.as_str(), "ecdlp-36" | "ss-36"))
                    .map(|curve| (curve.clone(), Backend::Auto))
                    .collect()
            } else {
                BTreeMap::new()
            };
            let config = Config {
                schema: SCHEMA.into(),
                handle: args.handle,
                curves: args.curves,
                alternate_curves: Vec::new(),
                backend: args.backend,
                curve_backends,
                threads: args.threads,
                device: args.device,
                gpu_threads: 32768,
                max_seconds_per_curve: args.max_seconds,
                curve_max_seconds: BTreeMap::new(),
                max_points: 1000000,
                dp_bits: None,
                curve_dp_bits: BTreeMap::new(),
                orbit: crate::native::Orbit::Endomorphism,
                state_dir: "daily-state".into(),
                submit: args.submit,
                beacon_wait_seconds: 120,
                prepared: BTreeMap::new(),
                field_logs: BTreeMap::new(),
                cuda_orbits: BTreeMap::new(),
                cuda_p96_special: false,
            };
            config.validate()?;
            crate::save_new(&args.out, &config)?;
            println!(
                "Saved {}. Submission {}. Start with: daily run --config {}",
                args.out.display(),
                if config.submit { "enabled" } else { "disabled" },
                args.out.display()
            );
            Ok(())
        }
        Command::Status { config, date } => {
            let (config, path) = load(&config)?;
            let date = date
                .map(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d"))
                .transpose()?
                .unwrap_or_else(|| Utc::now().date_naive());
            let dir = config.root(&path).join(date.to_string());
            let state = State::load_or_new(&dir.join("status.json"), &config, date)?;
            let mut output = serde_json::to_value(&state)?;
            output["attempt_order"] = serde_json::to_value(config.curves_for_date(date))?;
            for job in output["jobs"].as_array_mut().unwrap() {
                let curve = job["curve"].as_str().unwrap();
                let method = if config.field_logs.contains_key(curve) {
                    "field-logs"
                } else if config.prepared.contains_key(curve) {
                    "cuda-precomputed"
                } else if let Some(mode) = config.cuda_orbits.get(curve) {
                    match mode {
                        CudaOrbit::Cubic => "cuda-cubic-orbit",
                        CudaOrbit::Negation => "cuda-negation-orbit",
                    }
                } else {
                    backend_name(config.backend_for(curve))
                };
                let proof = proof_path(&dir, curve, state.round, &config.handle);
                let budget_seconds = config.budget_seconds(curve);
                job["method"] = method.into();
                job["budget_seconds"] = budget_seconds.into();
                job["process_lock_held"] =
                    runtime::JobLock::try_acquire(&runtime::proof_lock_path(&proof))?
                        .is_none()
                        .into();
            }
            println!("{}", serde_json::to_string_pretty(&output)?);
            Ok(())
        }
        Command::Retry { config, date } => {
            let (config, path) = load(&config)?;
            let date = date
                .map(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d"))
                .transpose()?;
            let root = config.root(&path);
            fs::create_dir_all(&root)?;
            let _lock = runtime::JobLock::acquire(&root.join("runner.lock"))?;
            if !reconcile_pending(&config, &root, date, true)? {
                return Err("some saved proofs remain pending; inspect daily status".into());
            }
            Ok(())
        }
        Command::Run(args) => {
            let (mut config, path) = load(&args.config)?;
            if matches!(config.backend, Backend::Cuda) {
                crate::require_cuda()?;
            }
            let root = config.root(&path);
            fs::create_dir_all(&root)?;
            let _lock = runtime::JobLock::acquire(&root.join("runner.lock"))?;
            loop {
                let (updated, _) = load(&path)?;
                if updated.handle != config.handle || updated.root(&path) != root {
                    return Err("daily profile identity changed; restart the runner for the new handle/directory".into());
                }
                config = updated;
                if matches!(config.backend, Backend::Cuda) {
                    crate::require_cuda()?;
                }
                let date = args
                    .date
                    .as_ref()
                    .map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d"))
                    .transpose()?
                    .unwrap_or_else(|| Utc::now().date_naive());
                match round(&config, &root, date, args.beacon.as_deref(), args.date.is_some()) {
                    Ok(true) => (),
                    Ok(false) if args.once => return Err("one or more daily jobs did not finish; inspect daily status and saved logs".into()),
                    Err(e) if args.once => return Err(e),
                    Err(e) => {
                        eprintln!("Daily round failed: {e}; retrying in 30 seconds; saved progress remains in {}", root.display());
                        thread::sleep(Duration::from_secs(30));
                        continue;
                    },
                    Ok(false) => (),
                }
                if args.once {
                    return Ok(());
                }
                // A long search or delayed beacon may have crossed midnight.
                // Start the current UTC round before entering the idle wait.
                if Utc::now().date_naive() != date {
                    continue;
                }
                let midnight = next_midnight(Utc::now())?;
                eprintln!(
                    "Next daily round at {midnight}; configuration {}",
                    path.display()
                );
                let mut retry = Instant::now();
                // Re-evaluate UTC after short sleeps, including after resume.
                while Utc::now() < midnight {
                    if retry.elapsed() >= Duration::from_secs(30) {
                        if let Err(error) = reconcile_pending(&config, &root, None, false) {
                            eprintln!("Saved-proof reconciliation failed: {error}");
                        }
                        match abandoned_preloader(&config, &root, date) {
                            Ok(true) => {
                                eprintln!("Preloaded field-log solver released its lock without a proof; starting the daily fallback");
                                break;
                            }
                            Ok(false) => (),
                            Err(error) => {
                                eprintln!("Preloaded-solver recovery check failed: {error}")
                            }
                        }
                        retry = Instant::now();
                    }
                    let remaining = (midnight - Utc::now()).num_milliseconds().max(1) as u64;
                    thread::sleep(Duration::from_millis(remaining.min(1000)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    #[test]
    fn field_log_handoff_waits_for_the_durable_external_proof() {
        let dir = std::env::temp_dir().join(format!(
            "ecdlp-daily-field-log-handoff-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let proof = dir.join("external-proof.json");
        let lock_path = runtime::proof_lock_path(&proof);
        let (ready, owner_ready) = std::sync::mpsc::channel();
        let owner_proof = proof.clone();
        let owner_lock = lock_path.clone();
        let owner = thread::spawn(move || {
            let lock = runtime::JobLock::acquire(&owner_lock).unwrap();
            ready.send(()).unwrap();
            thread::sleep(Duration::from_millis(150));
            fs::write(owner_proof, b"durable proof").unwrap();
            drop(lock);
        });
        owner_ready.recv().unwrap();
        let started = Instant::now();
        let acquired = wait_for_field_log_handoff(&proof, Duration::from_secs(2))
            .unwrap()
            .expect("the external solver released its lock");
        assert!(started.elapsed() >= Duration::from_millis(100));
        assert_eq!(fs::read(&proof).unwrap(), b"durable proof");
        drop(acquired);
        owner.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn field_log_handoff_times_out_without_stealing_the_lock() {
        let dir = std::env::temp_dir().join(format!(
            "ecdlp-daily-field-log-timeout-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let proof = dir.join("external-proof.json");
        let lock_path = runtime::proof_lock_path(&proof);
        let owner = runtime::JobLock::acquire(&lock_path).unwrap();
        assert!(
            wait_for_field_log_handoff(&proof, Duration::from_millis(60))
                .unwrap()
                .is_none()
        );
        assert!(runtime::JobLock::try_acquire(&lock_path).unwrap().is_none());
        drop(owner);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn stopped_prebeacon_wait_exits_before_network_fetch() {
        let error = obtain_beacon_checked(34801012, 1, || true).unwrap_err();
        assert!(error.to_string().contains("interrupted"));
    }
    #[test]
    fn released_preloader_lock_restarts_daily_fallback() {
        let root = std::env::temp_dir().join(format!(
            "ecdlp-daily-preloader-recovery-{}",
            std::process::id()
        ));
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let dir = root.join(date.to_string());
        fs::create_dir_all(&dir).unwrap();
        let mut config = test_config();
        config.curves = vec!["ss-36".into()];
        config.field_logs.insert(
            "ss-36".into(),
            FieldLogJob {
                logs: PathBuf::from("unused"),
                log_extension: None,
                descent_directory: None,
                trials: 1,
                attempt_seconds: 60,
            },
        );
        let state_path = dir.join("status.json");
        let mut state = State::load_or_new(&state_path, &config, date).unwrap();
        state.jobs[0].status = Status::Running;
        state.save(&state_path).unwrap();
        let proof = proof_path(&dir, "ss-36", state.round, &config.handle);
        let lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&proof)).unwrap();
        assert!(!abandoned_preloader(&config, &root, date).unwrap());
        drop(lock);
        assert!(abandoned_preloader(&config, &root, date).unwrap());
        assert!(!settle_abandoned_attempt(&mut state.jobs[0], 1_000).unwrap());
        assert_eq!(state.jobs[0].status, Status::Running);
        state.jobs[0].process_id = Some(std::process::id());
        state.save(&state_path).unwrap();
        assert!(!abandoned_preloader(&config, &root, date).unwrap());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn backward_clock_does_not_refund_an_abandoned_reservation() {
        let mut job = Job {
            curve: "ecdlp-96".into(),
            status: Status::Running,
            budget_used_ms: 10_000,
            attempts: 1,
            process_id: Some(42),
            attempt_started_unix_ms: Some(5_000),
            attempt_reserved_ms: Some(10_000),
            error: None,
            receipt: None,
        };
        assert!(settle_abandoned_attempt(&mut job, 4_000).unwrap());
        assert_eq!(job.budget_used_ms, 10_000);
        assert_eq!(job.status, Status::Stopped);
        assert_eq!(job.process_id, None);
    }
    pub(super) fn test_config() -> Config {
        Config {
            schema: SCHEMA.into(),
            handle: "daily_test".into(),
            curves: vec!["ecdlp-36".into()],
            alternate_curves: Vec::new(),
            backend: Backend::Auto,
            curve_backends: BTreeMap::new(),
            threads: Some(1),
            device: 0,
            gpu_threads: 32768,
            max_seconds_per_curve: 60,
            curve_max_seconds: BTreeMap::new(),
            max_points: 1000000,
            dp_bits: None,
            curve_dp_bits: BTreeMap::new(),
            orbit: crate::native::Orbit::Negation,
            state_dir: "state".into(),
            submit: false,
            beacon_wait_seconds: 120,
            prepared: BTreeMap::new(),
            field_logs: BTreeMap::new(),
            cuda_orbits: BTreeMap::new(),
            cuda_p96_special: false,
        }
    }
    #[test]
    fn alternate_daily_order_is_date_stable_and_preserves_every_job() {
        let mut config = test_config();
        config.backend = Backend::Cuda;
        config.curves = vec!["ecdlp-80".into(), "bn-96".into(), "ecdlp-96".into()];
        config.alternate_curves = vec!["ecdlp-80".into(), "ecdlp-96".into(), "bn-96".into()];
        config.validate().unwrap();
        let saved = serde_json::to_string(&config).unwrap();
        let reloaded: Config = serde_json::from_str(&saved).unwrap();
        let day = |year, month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap();
        assert_eq!(reloaded.curves_for_date(day(2026, 12, 19)), config.curves);
        assert_eq!(
            reloaded.curves_for_date(day(2026, 12, 20)),
            config.alternate_curves
        );
        assert_eq!(reloaded.curves_for_date(day(2026, 12, 21)), config.curves);
        assert_ne!(
            reloaded.curves_for_date(day(2026, 12, 31)),
            reloaded.curves_for_date(day(2027, 1, 1))
        );

        config.alternate_curves = vec!["ecdlp-80".into(), "bn-96".into(), "bn-96".into()];
        assert!(config.validate().is_err());
        config.alternate_curves = vec!["ecdlp-80".into(), "ecdlp-96".into()];
        assert!(config.validate().is_err());
        config.alternate_curves = vec!["ecdlp-80".into(), "ecdlp-96".into(), "ss-36".into()];
        assert!(config.validate().is_err());
        config.alternate_curves.clear();
        config.validate().unwrap();
        assert_eq!(config.curves_for_date(day(2026, 12, 20)), config.curves);
    }
    #[test]
    fn daily_cuda_capabilities_match_the_shared_kernel_catalog() {
        let mut config = test_config();
        config.backend = Backend::Cuda;
        for spec in ecdlp_core::curves::ALL_CURVES {
            config.curves = vec![spec.id.as_str().into()];
            assert_eq!(
                config.validate().is_ok(),
                crate::walk96::supported(spec.id),
                "{}",
                spec.id.as_str()
            );
        }
    }
    #[test]
    fn curve_budgets_override_the_default_without_restoring_spent_time() {
        let mut config = test_config();
        config.curves.push("ss-36".into());
        config.curve_max_seconds.insert("ecdlp-36".into(), 5);
        config.validate().unwrap();
        assert_eq!(config.available_seconds("ecdlp-36", 0), 5);
        assert_eq!(config.available_seconds("ecdlp-36", 1_500), 3);
        assert_eq!(config.available_seconds("ecdlp-36", 5_000), 0);
        assert_eq!(config.available_seconds("ecdlp-36", 60_000), 0);
        assert_eq!(config.available_seconds("ss-36", 0), 60);
        config.curve_max_seconds.insert("ecdlp-36".into(), 0);
        assert!(config.validate().is_err());
        config.curve_max_seconds.insert("ecdlp-36".into(), 86_401);
        assert!(config.validate().is_err());
        config.curve_max_seconds.insert("ecdlp-36".into(), 86_400);
        config.curve_max_seconds.insert("bn-96".into(), 60);
        assert!(config.validate().is_err());
    }
    #[test]
    fn certified_field_log_job_uses_bounded_auto_solve_without_rho_checkpoint() {
        use clap::Parser;
        let mut config = test_config();
        config.curves = vec!["ss-128".into()];
        config.threads = Some(8);
        config.max_seconds_per_curve = 7200;
        config.dp_bits = Some(17); // Used by other routes, never sent to field logs.
        config.field_logs.insert(
            "ss-128".into(),
            FieldLogJob {
                logs: PathBuf::from("certified-logs"),
                log_extension: Some(PathBuf::from("certified-extension.json")),
                descent_directory: Some(PathBuf::from("certified-cache")),
                trials: 10_000_000,
                attempt_seconds: 3600,
            },
        );
        config.validate().unwrap();
        assert_eq!(config.attempt_seconds("ss-128", 7200, 8000, false), 3600);
        assert_eq!(config.attempt_seconds("ss-128", 2800, 8000, false), 2800);
        assert_eq!(config.attempt_seconds("ss-128", 7200, 10, false), 8);
        assert_eq!(config.attempt_seconds("ss-128", 7200, 0, true), 3600);
        let command = solver_command(
            &config,
            "ss-128",
            NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
            Path::new("beacon.json"),
            Path::new("proof.json"),
            Path::new("state"),
            3600,
        )
        .unwrap();
        let arguments: Vec<String> = command
            .get_args()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        for pair in [
            ["--backend", "auto"],
            ["--field-logs", "certified-logs"],
            ["--log-extension", "certified-extension.json"],
            ["--sieve-descent", "certified-cache"],
            ["--sieve-trials", "10000000"],
            ["--max-seconds", "3600"],
            ["--threads", "8"],
        ] {
            assert!(arguments.windows(2).any(|args| args == pair));
        }
        assert!(!arguments.contains(&"--checkpoint".into()));
        assert!(!arguments.contains(&"--dp-bits".into()));
        let mut parse = vec!["ecdlp".to_string()];
        parse.extend(arguments);
        assert!(crate::Cli::try_parse_from(parse).is_ok());

        config.curve_backends.insert("ss-128".into(), Backend::Mov);
        assert!(config.validate().is_err());
        config.curve_backends.clear();
        config.curve_dp_bits.insert("ss-128".into(), 12);
        assert!(config.validate().is_err());
        config.curve_dp_bits.clear();
        config.field_logs.get_mut("ss-128").unwrap().trials = 0;
        assert!(config.validate().is_err());
        config.field_logs.get_mut("ss-128").unwrap().trials = 10_000_000;
        config.field_logs.get_mut("ss-128").unwrap().log_extension = Some(PathBuf::new());
        assert!(config.validate().is_err());
        config.field_logs.get_mut("ss-128").unwrap().log_extension = None;
        config.curves = vec!["ecdlp-36".into()];
        assert!(config.validate().is_err());
    }
    #[test]
    fn relative_field_logs_are_resolved_beside_daily_config() {
        let root = std::env::temp_dir().join(format!(
            "ecdlp-field-logs-daily-config-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("daily.json");
        let mut config = test_config();
        config.curves = vec!["ss-128".into()];
        config.field_logs.insert(
            "ss-128".into(),
            FieldLogJob {
                logs: PathBuf::from("../precomputation/field-logs"),
                log_extension: Some(PathBuf::from("../precomputation/extension.json")),
                descent_directory: Some(PathBuf::from("../precomputation/cache")),
                trials: 10_000_000,
                attempt_seconds: 3600,
            },
        );
        crate::save_new(&path, &config).unwrap();
        let (loaded, _) = load(&path).unwrap();
        assert_eq!(
            loaded.field_logs["ss-128"].logs,
            path.canonicalize()
                .unwrap()
                .parent()
                .unwrap()
                .join("../precomputation/field-logs")
        );
        assert_eq!(
            loaded.field_logs["ss-128"].descent_directory.as_deref(),
            Some(
                path.canonicalize()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("../precomputation/cache")
                    .as_path()
            )
        );
        assert_eq!(
            loaded.field_logs["ss-128"].log_extension.as_deref(),
            Some(
                path.canonicalize()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("../precomputation/extension.json")
                    .as_path()
            )
        );
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn completed_bounded_field_log_attempt_is_not_repeated_for_the_same_round() {
        let root = std::env::temp_dir().join(format!(
            "ecdlp-stopped-field-log-daily-{}",
            std::process::id()
        ));
        let date = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let dir = root.join(date.to_string());
        fs::create_dir_all(&dir).unwrap();
        let mut config = test_config();
        config.curves = vec!["ss-128".into()];
        config.max_seconds_per_curve = 7200;
        config.field_logs.insert(
            "ss-128".into(),
            FieldLogJob {
                logs: PathBuf::from("deliberately-absent-logs"),
                log_extension: None,
                descent_directory: None,
                trials: 10_000_000,
                attempt_seconds: 3600,
            },
        );
        let state_path = dir.join("status.json");
        let mut state = State::load_or_new(&state_path, &config, date).unwrap();
        state.jobs[0].status = Status::Stopped;
        state.jobs[0].attempts = 1;
        state.jobs[0].budget_used_ms = 3_600_000;
        state.save(&state_path).unwrap();
        let beacon = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/beacon-2026-12-13.json");
        assert!(!round(&config, &root, date, Some(&beacon), true).unwrap());
        let saved: State = serde_json::from_str(&read_bounded(&state_path).unwrap()).unwrap();
        assert_eq!(saved.jobs[0].status, Status::Stopped);
        assert_eq!(saved.jobs[0].attempts, 1);
        assert!(!dir.join("ss-128.stdout.log").exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn curve_backends_validate_capabilities_and_keep_checkpoints_separate() {
        use clap::Parser;
        let mut config = test_config();
        config.curves = vec!["ss-128".into(), "ss-192".into()];
        config.curve_backends.insert("ss-128".into(), Backend::Mov);
        config
            .curve_backends
            .insert("ss-192".into(), Backend::Native);
        config.validate().unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        for (curve, backend) in [("ss-128", "mov"), ("ss-192", "native")] {
            let command = solver_command(
                &config,
                curve,
                date,
                Path::new("beacon.json"),
                Path::new("proof.json"),
                Path::new("state"),
                60,
            )
            .unwrap();
            let arguments: Vec<String> = command
                .get_args()
                .map(|value| value.to_string_lossy().into_owned())
                .collect();
            assert!(arguments
                .windows(2)
                .any(|pair| pair == ["--backend", backend]));
            assert!(arguments.iter().any(|value| {
                value.ends_with(&format!("{curve}-{backend}-Negation.checkpoint"))
            }));
            let mut parse = vec!["ecdlp".to_string()];
            parse.extend(arguments);
            assert!(crate::Cli::try_parse_from(parse).is_ok());
        }
        config.curve_backends.insert("ss-128".into(), Backend::Cuda);
        assert!(config.validate().is_err());
        config.curve_backends.insert("ss-128".into(), Backend::Mov);
        config
            .curve_backends
            .insert("ecdlp-36".into(), Backend::Auto);
        assert!(config.validate().is_err());
    }
    #[test]
    fn mixed_cpu_cuda_overrides_validate_prepared_and_orbit_routes() {
        let mut config = test_config();
        config.curves = vec!["ecdlp-36".into(), "bn-96".into(), "ss-128".into()];
        config
            .curve_backends
            .insert("ecdlp-36".into(), Backend::Cuda);
        config.curve_backends.insert("bn-96".into(), Backend::Cuda);
        config.curve_backends.insert("ss-128".into(), Backend::Mov);
        config.prepared.insert(
            "ecdlp-36".into(),
            PreparedJob {
                table_cache: PathBuf::from("table.bin"),
                table_bits: 8,
                table_fill_percent: None,
                dp_bits: 4,
                gpu_threads: 32768,
                build_seconds: 60,
                search_seconds: 60,
            },
        );
        config.cuda_orbits.insert("bn-96".into(), CudaOrbit::Cubic);
        config.validate().unwrap();
        config
            .curve_backends
            .insert("bn-96".into(), Backend::Native);
        assert!(config.validate().is_err());
        config.curve_backends.insert("bn-96".into(), Backend::Cuda);
        config
            .curve_backends
            .insert("ecdlp-36".into(), Backend::Auto);
        assert!(config.validate().is_err());
    }
    #[test]
    fn curve_dp_bits_override_only_the_selected_checkpointed_solver() {
        fn arguments(config: &Config, curve: &str) -> Vec<String> {
            solver_command(
                config,
                curve,
                NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
                Path::new("beacon.json"),
                Path::new("proof.json"),
                Path::new("state"),
                60,
            )
            .unwrap()
            .get_args()
            .map(|value| value.to_string_lossy().into_owned())
            .collect()
        }
        fn dp_bits(args: &[String]) -> Option<&str> {
            args.windows(2)
                .find(|pair| pair[0] == "--dp-bits")
                .map(|pair| pair[1].as_str())
        }
        let mut config = test_config();
        config.backend = Backend::Cuda;
        config.curves = vec!["ecdlp-36".into(), "ecdlp-96".into(), "bn-96".into()];
        config.dp_bits = Some(12);
        config.curve_dp_bits.insert("ecdlp-96".into(), 27);
        config.curve_dp_bits.insert("bn-96".into(), 27);
        config.validate().unwrap();
        assert_eq!(dp_bits(&arguments(&config, "ecdlp-36")), Some("12"));
        assert_eq!(dp_bits(&arguments(&config, "ecdlp-96")), Some("27"));
        assert_eq!(dp_bits(&arguments(&config, "bn-96")), Some("27"));
        config.dp_bits = None;
        assert_eq!(dp_bits(&arguments(&config, "ecdlp-36")), None);

        config.curve_dp_bits.insert("ecdlp-96".into(), 0);
        assert!(config.validate().is_err());
        config.curve_dp_bits.insert("ecdlp-96".into(), 31);
        assert!(config.validate().is_err());
        config.curve_dp_bits.insert("ecdlp-96".into(), 27);
        config.curve_dp_bits.insert("ss-36".into(), 27);
        assert!(config.validate().is_err());
        config.curve_dp_bits.remove("ss-36");
        config.curve_dp_bits.insert("ecdlp-36".into(), 10);
        config.prepared.insert(
            "ecdlp-36".into(),
            PreparedJob {
                table_cache: PathBuf::from("table.bin"),
                table_bits: 8,
                table_fill_percent: None,
                dp_bits: 4,
                gpu_threads: 65536,
                build_seconds: 60,
                search_seconds: 60,
            },
        );
        assert!(config.validate().is_err());
    }
    #[test]
    fn daily_cuda_orbits_use_the_matching_solver_flag_and_separate_checkpoints() {
        use clap::Parser;
        let mut config = test_config();
        config.backend = Backend::Cuda;
        config.orbit = crate::native::Orbit::Endomorphism;
        config.curves = vec!["bn-96".into(), "ecdlp-96".into()];
        config.cuda_orbits.insert("bn-96".into(), CudaOrbit::Cubic);
        config
            .cuda_orbits
            .insert("ecdlp-96".into(), CudaOrbit::Negation);
        config.validate().unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        for (curve, flag, suffix) in [
            ("bn-96", "--cuda-cubic-orbit", "-cubic"),
            ("ecdlp-96", "--cuda-negation-orbit", "-negation"),
        ] {
            let command = solver_command(
                &config,
                curve,
                date,
                Path::new("beacon.json"),
                Path::new("proof.json"),
                Path::new("state"),
                60,
            )
            .unwrap();
            let arguments: Vec<String> = command
                .get_args()
                .map(|value| value.to_string_lossy().into_owned())
                .collect();
            assert!(arguments.contains(&flag.to_string()));
            assert!(arguments.iter().any(|value| {
                value.ends_with(&format!("{curve}-cuda-Endomorphism{suffix}.checkpoint"))
            }));
            let mut parse = vec!["ecdlp".to_string()];
            parse.extend(arguments);
            assert!(crate::Cli::try_parse_from(parse).is_ok());
        }
        config.backend = Backend::Auto;
        assert!(config.validate().is_err());
        config.backend = Backend::Cuda;
        config
            .cuda_orbits
            .insert("ecdlp-96".into(), CudaOrbit::Cubic);
        assert!(config.validate().is_err());
        config.cuda_orbits.remove("ecdlp-96");
        config.curves = vec!["ecdlp-96".into()];
        assert!(config.validate().is_err());
    }
    #[test]
    fn daily_p96_special_is_opt_in_and_preserves_checkpoint_identity() {
        let mut config = test_config();
        config.backend = Backend::Cuda;
        config.curves = vec!["ecdlp-96".into(), "bn-96".into()];
        config.validate().unwrap();
        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved.get("cuda_p96_special").is_none());
        let legacy: Config = serde_json::from_value(saved).unwrap();
        assert!(!legacy.cuda_p96_special);

        let date = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let command_for = |config: &Config, curve| {
            solver_command(
                config,
                curve,
                date,
                Path::new("beacon.json"),
                Path::new("proof.json"),
                Path::new("state"),
                60,
            )
            .unwrap()
        };
        let standard = command_for(&config, "ecdlp-96");
        assert!(standard
            .get_envs()
            .all(|(key, _)| key != "ECDLP_CUDA_P96_SPECIAL"));
        config.cuda_p96_special = true;
        config.validate().unwrap();
        let specialized = command_for(&config, "ecdlp-96");
        assert_eq!(
            specialized
                .get_envs()
                .find(|(key, _)| *key == "ECDLP_CUDA_P96_SPECIAL")
                .unwrap()
                .1,
            Some(std::ffi::OsStr::new("1"))
        );
        assert_eq!(
            standard.get_args().collect::<Vec<_>>(),
            specialized.get_args().collect::<Vec<_>>()
        );
        let bn = command_for(&config, "bn-96");
        assert!(bn
            .get_envs()
            .all(|(key, _)| key != "ECDLP_CUDA_P96_SPECIAL"));

        config.curves = vec!["bn-96".into()];
        assert!(config.validate().is_err());
        config.curves = vec!["ecdlp-96".into()];
        config.backend = Backend::Auto;
        assert!(config.validate().is_err());
    }
    #[test]
    fn prepared_daily_jobs_validate_and_launch_the_verified_cuda_command() {
        use clap::Parser;
        let mut config = test_config();
        config.backend = Backend::Cuda;
        config.curves = vec!["ecdlp-80".into()];
        config.prepared.insert(
            "ecdlp-80".into(),
            PreparedJob {
                table_cache: PathBuf::from("tables/ecdlp-80.bin"),
                table_bits: 29,
                table_fill_percent: None,
                dp_bits: 12,
                gpu_threads: 65536,
                build_seconds: 1800,
                search_seconds: 1800,
            },
        );
        config.validate().unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let command = solver_command(
            &config,
            "ecdlp-80",
            date,
            Path::new("beacon.json"),
            Path::new("proof.json"),
            Path::new("state"),
            3600,
        )
        .unwrap();
        let arguments: Vec<String> = command
            .get_args()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        assert_eq!(arguments.first().unwrap(), "cuda-precomputed");
        assert!(arguments
            .windows(2)
            .any(|v| v == ["--table-cache", "tables/ecdlp-80.bin"]));
        assert!(arguments.windows(2).any(|v| v == ["--max-seconds", "1800"]));
        assert!(!arguments.contains(&"--checkpoint".into()));
        let mut parse = vec!["ecdlp".to_string()];
        parse.extend(arguments);
        #[cfg(feature = "cuda")]
        assert!(crate::Cli::try_parse_from(parse).is_ok());
        #[cfg(not(feature = "cuda"))]
        assert!(crate::Cli::try_parse_from(parse).is_err());

        config
            .prepared
            .get_mut("ecdlp-80")
            .unwrap()
            .table_fill_percent = Some(75);
        config.validate().unwrap();
        let high_fill = solver_command(
            &config,
            "ecdlp-80",
            date,
            Path::new("beacon.json"),
            Path::new("proof.json"),
            Path::new("state"),
            3600,
        )
        .unwrap();
        let high_fill_args: Vec<String> = high_fill
            .get_args()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        assert!(high_fill_args
            .windows(2)
            .any(|v| v == ["--table-fill-percent", "75"]));
        #[cfg(feature = "cuda")]
        {
            let mut parse = vec!["ecdlp".to_string()];
            parse.extend(high_fill_args);
            assert!(crate::Cli::try_parse_from(parse).is_ok());
        }
        config
            .prepared
            .get_mut("ecdlp-80")
            .unwrap()
            .table_fill_percent = Some(76);
        assert!(config.validate().is_err());
        config
            .prepared
            .get_mut("ecdlp-80")
            .unwrap()
            .table_fill_percent = None;

        config.backend = Backend::Auto;
        assert!(config.validate().is_err());
        config.backend = Backend::Cuda;
        config.curves = vec!["ecdlp-96".into()];
        assert!(config.validate().is_err());
        config.curves = vec!["ecdlp-80".into()];
        config.prepared.get_mut("ecdlp-80").unwrap().dp_bits = 25;
        assert!(config.validate().is_err());
        config.prepared.get_mut("ecdlp-80").unwrap().dp_bits = 12;
        config
            .cuda_orbits
            .insert("ecdlp-80".into(), CudaOrbit::Negation);
        assert!(config.validate().is_err());
    }
    #[test]
    fn relative_prepared_cache_is_resolved_beside_daily_config() {
        let root = std::env::temp_dir().join(format!(
            "ecdlp-prepared-daily-config-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("daily.json");
        let mut config = test_config();
        config.backend = Backend::Cuda;
        config.prepared.insert(
            "ecdlp-36".into(),
            PreparedJob {
                table_cache: PathBuf::from("public-tables/ecdlp-36.bin"),
                table_bits: 8,
                table_fill_percent: None,
                dp_bits: 4,
                gpu_threads: 32768,
                build_seconds: 300,
                search_seconds: 60,
            },
        );
        crate::save_new(&path, &config).unwrap();
        let (loaded, _) = load(&path).unwrap();
        assert_eq!(
            loaded.prepared["ecdlp-36"].table_cache,
            path.canonicalize()
                .unwrap()
                .parent()
                .unwrap()
                .join("public-tables/ecdlp-36.bin")
        );
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn daily_commands_require_identity_and_explicit_offline_round() {
        use clap::Parser;
        assert!(crate::Cli::try_parse_from(["test", "daily", "init"]).is_err());
        assert!(
            crate::Cli::try_parse_from(["test", "daily", "run", "--beacon", "b.json"]).is_err()
        );
        assert!(crate::Cli::try_parse_from([
            "test", "daily", "run", "--once", "--beacon", "b.json"
        ])
        .is_err());
        assert!(crate::Cli::try_parse_from([
            "test",
            "daily",
            "run",
            "--once",
            "--date",
            "2026-12-06",
            "--beacon",
            "b.json"
        ])
        .is_ok());
        let mut config = test_config();
        assert!(!config.submit);
        config.threads = Some(0);
        assert!(config.validate().is_err());
    }
    #[test]
    fn existing_saved_proofs_are_verified_without_resolving_or_resigning() {
        let root =
            std::env::temp_dir().join(format!("ecdlp-daily-reconcile-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut config = test_config();
        let proof = crate::tests::fixture();
        config.handle = proof.handle.clone();
        let date = date_for_daily_round(proof.beacon.round).unwrap();
        let state_path = root.join("status.json");
        let mut state = State::load_or_new(&state_path, &config, date).unwrap();
        let path = proof_path(&root, &proof.curve_id, proof.beacon.round, &proof.handle);
        crate::save_new(&path, &proof).unwrap();
        let original = fs::read(&path).unwrap();
        for _ in 0..2 {
            assert!(reconcile_job(&config, &mut state, 0, &path, &state_path, true).unwrap());
            assert_eq!(state.jobs[0].status, Status::Solved);
            assert_eq!(state.jobs[0].attempts, 0);
            assert_eq!(fs::read(&path).unwrap(), original);
        }
        config.handle = "wrong_handle".into();
        assert!(!reconcile_job(&config, &mut state, 0, &path, &state_path, true).unwrap());
        assert_eq!(state.jobs[0].status, Status::Failed);
        fs::remove_file(path).unwrap();
        fs::remove_file(state_path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn midnight_is_utc_across_year_and_dst_boundaries() {
        for (now, expected) in [
            ("2026-12-31T23:59:59Z", "2027-01-01T00:00:00+00:00"),
            ("2026-03-08T06:59:59Z", "2026-03-09T00:00:00+00:00"),
            ("2026-11-01T05:59:59Z", "2026-11-02T00:00:00+00:00"),
        ] {
            assert_eq!(
                next_midnight(
                    DateTime::parse_from_rfc3339(now)
                        .unwrap()
                        .with_timezone(&Utc)
                )
                .unwrap()
                .to_rfc3339(),
                expected
            );
        }
        assert_eq!(
            next_midnight(Utc.with_ymd_and_hms(2026, 12, 7, 0, 0, 0).unwrap())
                .unwrap()
                .date_naive()
                .to_string(),
            "2026-12-08"
        );
    }
    #[test]
    fn durable_budget_and_identity_survive_restart_and_curve_addition() {
        let root = std::env::temp_dir().join(format!("ecdlp-daily-state-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("state.json");
        let mut config = test_config();
        config.validate().unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let mut state = State::load_or_new(&path, &config, date).unwrap();
        state.jobs[0].budget_used_ms = 60000;
        state.jobs[0].status = Status::Running;
        state.save(&path).unwrap();
        config.curves.push("ss-36".into());
        let resumed = State::load_or_new(&path, &config, date).unwrap();
        assert_eq!(resumed.jobs.len(), 2);
        assert_eq!(resumed.jobs[0].budget_used_ms, 60000);
        config.handle = "different".into();
        assert!(State::load_or_new(&path, &config, date).is_err());
        config.handle = "daily_test".into();
        config.curves.push("ss-36".into());
        assert!(config.validate().is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
