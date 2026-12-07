//! Outbound workers retain one durable in-flight batch until an exact ACK.
use super::*;
use clap::{Args as ClapArgs, ValueEnum};
mod producer;
use std::{
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Backend {
    Cuda,
    CpuCheck,
}
#[derive(ClapArgs, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Args {
    #[arg(long)]
    pub(super) connect: String,
    #[arg(long)]
    pub(super) server_name: String,
    #[arg(long)]
    pub(super) tls: PathBuf,
    #[arg(long)]
    pub(super) job_id: String,
    #[arg(long, default_value = "worker-state")]
    pub(super) state_dir: PathBuf,
    #[arg(long, value_delimiter = ',', default_value = "0")]
    pub(super) devices: Vec<usize>,
    /// cpu-check executes the GPU arithmetic on CPU for integration diagnostics
    #[arg(long, value_enum, default_value = "cuda")]
    pub(super) backend: Backend,
    #[arg(long,default_value_t=32768,value_parser=clap::value_parser!(u32).range(128..=65536))]
    pub(super) gpu_threads: u32,
    #[arg(long,default_value_t=86400,value_parser=clap::value_parser!(u64).range(1..=86400))]
    pub(super) seconds: u64,
    /// Aggregate endpoints between durable network batches
    #[arg(long,default_value_t=100,value_parser=clap::value_parser!(u64).range(1..=1000))]
    pub(super) flush_ms: u64,
    /// Retry only a saved in-flight batch; never initialize a GPU or search
    #[arg(long)]
    pub(super) replay_only: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    schema: String,
    job_id: String,
    certificate_sha256: String,
    stream: String,
    next_sequence: u64,
    pending_hex: Option<String>,
    pending_sha256: Option<String>,
}
impl State {
    fn load(path: &Path, job: &[u8; 32], certificate: &[u8]) -> Result<Self> {
        let expected = hex::encode(Sha256::digest(certificate));
        let state: Self = if path.exists() {
            let mut raw = Vec::new();
            fs::File::open(path)?
                .take((store::MAX_BATCH_BYTES * 2 + 4097) as u64)
                .read_to_end(&mut raw)?;
            if raw.len() > store::MAX_BATCH_BYTES * 2 + 4096 {
                return Err("worker state exceeds size limit".into());
            }
            serde_json::from_slice(&raw)?
        } else {
            let mut stream = [0; 16];
            getrandom::getrandom(&mut stream).map_err(|e| e.to_string())?;
            Self {
                schema: "ecdlp-participant/worker-state/v1".into(),
                job_id: hex::encode(job),
                certificate_sha256: expected.clone(),
                stream: hex::encode(stream),
                next_sequence: 1,
                pending_hex: None,
                pending_sha256: None,
            }
        };
        if state.schema != "ecdlp-participant/worker-state/v1"
            || state.job_id != hex::encode(job)
            || state.certificate_sha256 != expected
            || state.next_sequence == 0
        {
            return Err("worker state identity mismatch".into());
        }
        state.stream()?;
        if let Some(pending) = &state.pending_hex {
            if pending.len() > store::MAX_BATCH_BYTES * 2 {
                return Err("pending worker batch exceeds limit".into());
            }
            let batch = store::Batch::decode(&hex::decode(pending)?)?;
            if state.pending_sha256.as_deref()
                != Some(network::batch_digest(job, &hex::decode(pending)?).as_str())
            {
                return Err("saved pending batch checksum mismatch".into());
            }
            if batch.job_id != *job
                || batch.sequence != state.next_sequence
                || batch.worker != network::worker_id(certificate, &state.stream()?)
            {
                return Err("pending batch identity mismatch".into());
            }
        } else if state.pending_sha256.is_some() {
            return Err("worker state has a checksum without a pending batch".into());
        }
        Ok(state)
    }
    fn stream(&self) -> Result<[u8; 16]> {
        let stream = hex::decode(&self.stream)?
            .try_into()
            .map_err(|_| "invalid saved worker stream")?;
        if stream == [0; 16] {
            return Err("saved worker stream is zero".into());
        }
        Ok(stream)
    }
}
extern "C" {
    fn host_batch(w: *mut Walk, table: *const Walk, params: *const Params);
}
struct Cpu {
    reference: Reference,
    target: crate::general::Point,
    table: Vec<Walk>,
    states: Vec<Walk>,
    seed: u64,
    age: u64,
    dp: u32,
}
impl Cpu {
    fn new(context: &Context) -> Result<Self> {
        let reference = Reference::new(CurveId::from_str(&context.manifest.job.curve).unwrap())?;
        let seed = random_seed()?;
        let table = reference.table(&context.target, context.manifest.job.seed);
        let states = reference.states(&context.target, seed, 8);
        let mut check = states.clone();
        // SAFETY: fixed eight-walk/64-table ABI of the shared production kernel.
        unsafe { host_batch(check.as_mut_ptr(), table.as_ptr(), &reference.params) };
        for w in check {
            let infinity = w.x == U::default() && w.y == U::default();
            if (!infinity && !reference.valid(w))
                || integer(w.a) >= reference.c.n
                || integer(w.b) >= reference.c.n
                || reference.expected(w, &context.target) != reference.point(w)
            {
                return Err("CPU-check kernel self-test failed".into());
            }
        }
        Ok(Self {
            reference,
            target: context.target.clone(),
            table,
            states,
            seed,
            age: 0,
            dp: context.manifest.job.dp_bits,
        })
    }
    fn next(&mut self) -> Result<(Vec<Walk>, u64)> {
        let mut records = Vec::new();
        for _ in 0..1024 {
            // SAFETY: all buffers are initialized and retain their fixed ABI sizes.
            unsafe {
                host_batch(
                    self.states.as_mut_ptr(),
                    self.table.as_ptr(),
                    &self.reference.params,
                )
            };
            for &w in &self.states {
                if w.x.0[0] & ((1 << self.dp) - 1) == 0
                    && (w.x != U::default() || w.y != U::default())
                {
                    records.push(w);
                }
            }
        }
        self.age += 1024;
        if self.age > 32 * (1u64 << self.dp) {
            self.seed = random_seed()?;
            self.age = 0;
            self.states = self.reference.states(&self.target, self.seed, 8);
        }
        Ok((records, 8192))
    }
}
fn random_seed() -> Result<u64> {
    let mut bytes = [0; 8];
    getrandom::getrandom(&mut bytes).map_err(|e| e.to_string())?;
    Ok(u64::from_le_bytes(bytes))
}
enum Generator {
    Cpu(Box<Cpu>),
    #[cfg(feature = "cuda")]
    Gpu(Box<crate::cuda::ClusterDevice>),
}
impl Generator {
    fn new(context: &Context, backend: Backend, device: usize, threads: u32) -> Result<Self> {
        match backend {
            Backend::CpuCheck => Ok(Self::Cpu(Box::new(Cpu::new(context)?))),
            Backend::Cuda => {
                #[cfg(feature = "cuda")]
                {
                    Ok(Self::Gpu(Box::new(crate::cuda::ClusterDevice::new(
                        &context.reference,
                        &context.target,
                        context.manifest.job.seed,
                        random_seed()?,
                        device,
                        threads,
                        context.manifest.job.dp_bits,
                    )?)))
                }
                #[cfg(not(feature = "cuda"))]
                {
                    let _ = (device, threads);
                    Err("this binary has no CUDA backend".into())
                }
            }
        }
    }
    fn next(&mut self) -> Result<(Vec<Walk>, u64)> {
        match self {
            Self::Cpu(c) => c.next(),
            #[cfg(feature = "cuda")]
            Self::Gpu(g) => g.next(),
        }
    }
}
pub(super) fn transient(error: &(dyn std::error::Error + 'static)) -> bool {
    error.downcast_ref::<std::io::Error>().is_some_and(|e| {
        matches!(
            e.kind(),
            std::io::ErrorKind::ConnectionRefused
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::ConnectionAborted
                | std::io::ErrorKind::TimedOut
                | std::io::ErrorKind::UnexpectedEof
                | std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::NotConnected
                | std::io::ErrorKind::WouldBlock
                | std::io::ErrorKind::Interrupted
        )
    })
}
fn pause(stop: &AtomicBool) {
    for _ in 0..5 {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
}
fn validate_ack(
    ack: &serde_json::Value,
    raw: &[u8],
    worker: &[u8; 16],
    job: &[u8; 32],
    sequence: u64,
) -> Result<bool> {
    if ack["ok"] != true {
        return Err(format!("coordinator rejected batch: {}", ack["error"]).into());
    }
    if ack["durable"] != true
        || ack["job_id"] != hex::encode(job)
        || ack["worker"] != hex::encode(worker)
        || ack["sequence"] != sequence
        || ack["batch_sha256"] != network::batch_digest(job, raw)
    {
        return Err("coordinator acknowledgement does not match saved batch".into());
    }
    Ok(ack["solution_verified"]
        .as_bool()
        .ok_or("missing acknowledged solution status")?)
}
fn device(
    args: &Args,
    job: [u8; 32],
    certificate: &[u8],
    config: Arc<rustls::ClientConfig>,
    device: usize,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let directory = args
        .state_dir
        .join(hex::encode(job))
        .join(format!("device-{device}"));
    fs::create_dir_all(&directory)?;
    let _lock = runtime::JobLock::acquire(&directory.join("worker.lock"))?;
    let state_path = directory.join("state.json");
    let mut state = State::load(&state_path, &job, certificate)?;
    runtime::atomic_json(&state_path, &state)?;
    let worker = network::worker_id(certificate, &state.stream()?);
    let started = Instant::now();
    let mut client: Option<network::Client> = None;
    let mut producer = None;
    while !stop.load(Ordering::Relaxed) && started.elapsed() < Duration::from_secs(args.seconds) {
        if args.replay_only && state.pending_hex.is_none() {
            return Ok(());
        }
        if client.is_none() {
            match network::Client::connect(
                &args.connect,
                &args.server_name,
                config.clone(),
                &job,
                &state.stream()?,
                stop.clone(),
            ) {
                Ok(c) => {
                    if c.worker != worker
                        || c.last > state.next_sequence
                        || c.last.saturating_add(1) < state.next_sequence
                        || (c.last == state.next_sequence && state.pending_hex.is_none())
                    {
                        return Err("coordinator/worker sequence or TLS identity mismatch".into());
                    }
                    if c.solved && state.pending_hex.is_none() {
                        println!("Device {device}: coordinator has verified the solution");
                        return Ok(());
                    }
                    client = Some(c);
                }
                Err(error) if transient(error.as_ref()) => {
                    eprintln!(
                        "Device {device}: connection interrupted; saved batch retained: {error}"
                    );
                    pause(&stop);
                    continue;
                }
                Err(error) => return Err(error),
            }
        }
        let current = client.as_mut().unwrap();
        if state.pending_hex.is_none() {
            if producer.is_none() {
                producer = Some(producer::Producer::new(
                    current.context.clone(),
                    args.backend,
                    device,
                    args.gpu_threads,
                    args.flush_ms,
                    started + Duration::from_secs(args.seconds),
                    stop.clone(),
                )?);
            }
            let Some((records, ops)) = producer.as_ref().unwrap().next()? else {
                break;
            };
            let raw = store::Batch {
                job_id: job,
                worker,
                sequence: state.next_sequence,
                ops,
                records,
            }
            .encode();
            state.pending_sha256 = Some(network::batch_digest(&job, &raw));
            state.pending_hex = Some(hex::encode(raw));
            runtime::atomic_json(&state_path, &state)?;
        }
        let raw = hex::decode(state.pending_hex.as_ref().unwrap())?;
        match current.send(&raw) {
            Ok(ack) => {
                let solved = validate_ack(&ack, &raw, &worker, &job, state.next_sequence)?;
                state.next_sequence = state
                    .next_sequence
                    .checked_add(1)
                    .ok_or("worker sequence exhausted")?;
                state.pending_hex = None;
                state.pending_sha256 = None;
                runtime::atomic_json(&state_path, &state)?;
                if solved || args.replay_only {
                    println!(
                        "Device {device}: saved batch acknowledged; solution verified: {solved}"
                    );
                    return Ok(());
                }
            }
            Err(error) if transient(error.as_ref()) => {
                eprintln!("Device {device}: ACK not confirmed; retaining exact batch: {error}");
                client = None;
                pause(&stop);
            }
            Err(error) => return Err(error),
        }
    }
    if let Some(producer) = producer.as_mut() {
        producer.finish()?;
    }
    println!(
        "Device {device}: stopped; durable worker state {}",
        state_path.display()
    );
    Ok(())
}
pub fn run(args: Args) -> Result<()> {
    run_with_stop(args, network::stop_flag()?)
}
pub(super) fn run_with_stop(args: Args, stop: Arc<AtomicBool>) -> Result<()> {
    if !(128..=65536).contains(&args.gpu_threads)
        || !(1..=86400).contains(&args.seconds)
        || !(1..=1000).contains(&args.flush_ms)
    {
        return Err(
            "invalid worker limits: gpu_threads 128–65536, seconds 1–86400, flush_ms 1–1000".into(),
        );
    }
    if matches!(args.backend, Backend::Cuda) && !args.replay_only {
        crate::require_cuda()?;
    }
    let mut unique = std::collections::HashSet::new();
    if args.devices.is_empty()
        || args.devices.len() > 16
        || args.devices.iter().any(|d| !unique.insert(d))
    {
        return Err("choose 1–16 distinct device indices".into());
    }
    let job = hex::decode(&args.job_id)?
        .try_into()
        .map_err(|_| "job ID must be 32-byte hex")?;
    let certificate = tls::read_file(&args.tls.join("identity.der"))?;
    let config = tls::client(&args.tls)?;
    let results = thread::scope(|scope| {
        let mut handles = Vec::new();
        for &index in &args.devices {
            let (args, certificate) = (&args, &certificate);
            let config = config.clone();
            let stop = stop.clone();
            handles.push(scope.spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    device(args, job, certificate, config, index, stop.clone())
                }))
                .map_err(|_| "device worker panicked".to_owned())
                .and_then(|r| r.map_err(|e| e.to_string()));
                if result.is_err() {
                    stop.store(true, Ordering::Relaxed);
                }
                result
            }));
        }
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("device worker panicked".into()))
            })
            .collect::<Vec<_>>()
    });
    for result in results {
        result?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acknowledgements_bind_every_saved_batch_field() {
        let job = [1; 32];
        let worker = [2; 16];
        let raw = store::Batch {
            job_id: job,
            worker,
            sequence: 7,
            ops: 8192,
            records: Vec::new(),
        }
        .encode();
        let ack = serde_json::json!({"ok":true,"durable":true,"job_id":hex::encode(job),"worker":hex::encode(worker),
            "sequence":7,"batch_sha256":network::batch_digest(&job,&raw),"solution_verified":false});
        assert!(!validate_ack(&ack, &raw, &worker, &job, 7).unwrap());
        for field in [
            "ok",
            "durable",
            "job_id",
            "worker",
            "sequence",
            "batch_sha256",
            "solution_verified",
        ] {
            let mut invalid = ack.clone();
            invalid[field] = serde_json::Value::Null;
            assert!(
                validate_ack(&invalid, &raw, &worker, &job, 7).is_err(),
                "{field}"
            );
        }
    }
    #[test]
    fn worker_pending_state_binds_stream_certificate_sequence_and_payload() {
        let root = std::env::temp_dir().join(format!(
            "ecdlp-worker-state-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("state.json");
        let job = [1; 32];
        let certificate = b"component-test-certificate";
        let mut state = State::load(&path, &job, certificate).unwrap();
        let raw = store::Batch {
            job_id: job,
            worker: network::worker_id(certificate, &state.stream().unwrap()),
            sequence: 1,
            ops: 10,
            records: Vec::new(),
        }
        .encode();
        state.pending_hex = Some(hex::encode(&raw));
        state.pending_sha256 = Some(network::batch_digest(&job, &raw));
        runtime::atomic_json(&path, &state).unwrap();
        let original = fs::read(&path).unwrap();
        assert_eq!(
            State::load(&path, &job, certificate).unwrap().pending_hex,
            state.pending_hex
        );
        assert!(State::load(&path, &[2; 32], certificate).is_err());
        assert!(State::load(&path, &job, b"another certificate").is_err());
        for field in ["stream", "next_sequence", "pending_sha256"] {
            let mut invalid = serde_json::to_value(&state).unwrap();
            invalid[field] = if field == "next_sequence" {
                2.into()
            } else {
                "00".into()
            };
            runtime::atomic_json(&path, &invalid).unwrap();
            assert!(State::load(&path, &job, certificate).is_err(), "{field}");
        }
        fs::write(&path, &original).unwrap();
        let mut corrupt = serde_json::to_value(&state).unwrap();
        let mut raw = raw;
        raw[56] ^= 1;
        corrupt["pending_hex"] = hex::encode(raw).into();
        runtime::atomic_json(&path, &corrupt).unwrap();
        assert!(State::load(&path, &job, certificate).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
