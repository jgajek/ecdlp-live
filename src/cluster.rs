//! Shared CUDA jobs, durable collision storage, and mutually authenticated workers.
use crate::{protocol::*, runtime, walk96::*, Result};
use clap::Subcommand;
use ecdlp_core::{curves::CurveId, keygen::derive_public_key};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
mod hub;
mod network;
mod profile;
mod store;
mod tls;
mod worker;

const ENGINE: &str = "cuda-mont96-v2";
const SCHEMA: &str = "ecdlp-participant/cluster-job/v1";

#[derive(Subcommand)]
pub enum Command {
    /// Create a coordinator, shared job, and password for workers to join
    Init(profile::Init),
    /// Start or resume a coordinator/worker using its saved profile
    Start(profile::Start),
    /// Read live authenticated progress using a saved profile
    Check(profile::Check),
    /// Join with a password, save a worker identity, and check in for work
    Join(hub::Join),
    /// Choose a prepared job for all enrolled workers, or pause assignments
    Assign(hub::Assign),
    /// Generate a private cluster CA, server identity and named worker identities
    TlsInit {
        #[arg(long, default_value = "cluster-tls")]
        directory: PathBuf,
        #[arg(long)]
        server_name: String,
        #[arg(long, value_delimiter = ',', required = true)]
        workers: Vec<String>,
    },
    /// Serve one shared job over mutually authenticated TLS
    Serve(network::Args),
    /// Contribute GPU work to an authenticated coordinator
    Worker(worker::Args),
    /// Read the live coordinator's authenticated status without contributing work
    RemoteStatus(network::InspectArgs),
    /// Prepare an immutable shared job; does not launch GPUs or submit anything
    Prepare {
        #[arg(long, value_parser = crate::parse_curve)]
        curve: String,
        #[arg(long, value_parser = crate::parse_handle)]
        handle: String,
        #[arg(long)]
        date: Option<String>,
        #[arg(long)]
        beacon: Option<PathBuf>,
        #[arg(long)]
        directory: PathBuf,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=30))]
        dp_bits: u32,
        #[arg(long, default_value_t = 1000000, value_parser = clap::value_parser!(u64).range(1..=1000000000))]
        max_points: u64,
        #[arg(long, default_value_t = 1073741824, value_parser = clap::value_parser!(u64).range(1024..=1099511627776))]
        max_journal_bytes: u64,
    },
    /// Replay and verify the coordinator's durable journal
    Status {
        #[arg(long)]
        directory: PathBuf,
    },
    /// Import one trusted local binary batch (development/offline transport)
    Ingest {
        #[arg(long)]
        directory: PathBuf,
        #[arg(long)]
        batch: PathBuf,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    schema: String,
    created_utc: String,
    engine: String,
    engine_sha256: String,
    curve: String,
    handle: String,
    beacon: Beacon,
    seed: u64,
    dp_bits: u32,
    public_key: String,
    table_sha256: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    job: Job,
    job_id: String,
    max_points: u64,
    max_journal_bytes: u64,
}
#[derive(Clone)]
struct Context {
    manifest: Manifest,
    id: [u8; 32],
    reference: Reference,
    target: crate::general::Point,
}
fn engine_hash() -> String {
    // Git's CRLF checkout conversion must not partition Windows/Linux workers.
    hex::encode(Sha256::digest(
        include_str!("cuda_kernel.cu")
            .replace("\r\n", "\n")
            .as_bytes(),
    ))
}
fn job_id(job: &Job) -> Result<[u8; 32]> {
    Ok(Sha256::digest(serde_json::to_vec(job)?).into())
}
fn table_hash(reference: &Reference, target: &crate::general::Point, seed: u64) -> String {
    let mut hash = Sha256::new();
    for w in reference.table(target, seed) {
        hash.update(store::record_bytes(w));
    }
    let p = reference.params;
    for v in [p.p, p.n, p.one, p.curve_a, p.r2] {
        for word in v.0 {
            hash.update(word.to_le_bytes());
        }
    }
    hash.update(p.n0.to_le_bytes());
    hex::encode(hash.finalize())
}
impl Context {
    fn from_manifest(manifest: Manifest) -> Result<Self> {
        let job = &manifest.job;
        if job.schema != SCHEMA
            || job.engine != ENGINE
            || job.engine_sha256 != engine_hash()
            || !(1..=30).contains(&job.dp_bits)
            || !(1..=1000000000).contains(&manifest.max_points)
            || !(1024..=1099511627776).contains(&manifest.max_journal_bytes)
        {
            return Err("unsupported cluster job, engine or limits".into());
        }
        crate::parse_handle(&job.handle)?;
        chrono::DateTime::parse_from_rfc3339(&job.created_utc)?;
        validate_daily_round(job.beacon.round)?;
        verify_beacon(&job.beacon)?;
        let curve = CurveId::from_str(&job.curve).ok_or("unknown cluster curve")?;
        let reference = Reference::new(curve)?;
        let key = derive_public_key(
            curve,
            job.beacon.round,
            &randomness_bytes(&job.beacon.randomness)?,
        )?;
        let target = reference.group.target(&key)?;
        if job.public_key != key.compressed_hex
            || job.table_sha256 != table_hash(&reference, &target, job.seed)
        {
            return Err("cluster target or transition table mismatch".into());
        }
        let id = job_id(job)?;
        if manifest.job_id != hex::encode(id) {
            return Err("cluster job digest mismatch".into());
        }
        Ok(Self {
            manifest,
            id,
            reference,
            target,
        })
    }
    fn load(directory: &Path) -> Result<Self> {
        Self::from_manifest(serde_json::from_str(&read_bounded(
            &directory.join("job.json"),
        )?)?)
    }
}

struct Preparation {
    curve: String,
    handle: String,
    date: Option<String>,
    beacon: Option<PathBuf>,
    dp_bits: u32,
    max_points: u64,
    max_journal_bytes: u64,
}
fn prepare(request: Preparation) -> Result<Context> {
    let Preparation {
        curve,
        handle,
        date,
        beacon,
        dp_bits,
        max_points,
        max_journal_bytes,
    } = request;
    let round = daily_round(date.as_deref())?;
    let beacon: Beacon = match beacon {
        Some(path) => serde_json::from_str(&read_bounded(&path)?)?,
        None => fetch_beacon(round)?,
    };
    if beacon.round != round {
        return Err("beacon belongs to a different daily round".into());
    }
    verify_beacon(&beacon)?;
    let curve_id = CurveId::from_str(&curve).ok_or("unknown cluster curve")?;
    let reference = Reference::new(curve_id)?;
    let key = derive_public_key(curve_id, round, &randomness_bytes(&beacon.randomness)?)?;
    let target = reference.group.target(&key)?;
    let job = Job {
        schema: SCHEMA.into(),
        created_utc: chrono::Utc::now().to_rfc3339(),
        engine: ENGINE.into(),
        engine_sha256: engine_hash(),
        curve,
        handle,
        beacon,
        seed: round,
        dp_bits,
        public_key: key.compressed_hex,
        table_sha256: table_hash(&reference, &target, round),
    };
    Context::from_manifest(Manifest {
        job_id: hex::encode(job_id(&job)?),
        job,
        max_points,
        max_journal_bytes,
    })
}
fn initialize(directory: &Path, context: &Context) -> Result<()> {
    fs::create_dir_all(directory)?;
    let _lock = runtime::JobLock::acquire(&directory.join("coordinator.lock"))?;
    crate::save_new(&directory.join("job.json"), &context.manifest)?;
    let journal = store::Store::open(&directory.join("points.log"), context)?;
    println!("{}", journal.status());
    Ok(())
}

pub fn run(command: Command) -> Result<()> {
    match command {
        Command::Init(args) => profile::init(args)?,
        Command::Start(args) => profile::start(args)?,
        Command::Check(args) => profile::check(args)?,
        Command::Join(args) => hub::join(args)?,
        Command::Assign(args) => hub::assign(args)?,
        Command::TlsInit {
            directory,
            server_name,
            workers,
        } => tls::init(&directory, &server_name, &workers)?,
        Command::Serve(args) => network::run(args)?,
        Command::Worker(args) => worker::run(args)?,
        Command::RemoteStatus(args) => network::inspect(args)?,
        Command::Prepare {
            curve,
            handle,
            date,
            beacon,
            directory,
            dp_bits,
            max_points,
            max_journal_bytes,
        } => {
            let context = prepare(Preparation {
                curve,
                handle,
                date,
                beacon,
                dp_bits,
                max_points,
                max_journal_bytes,
            })?;
            initialize(&directory, &context)?;
        }
        Command::Status { directory } => {
            let _lock = runtime::JobLock::acquire(&directory.join("coordinator.lock"))?;
            let context = Context::load(&directory)?;
            let journal = store::Store::open(&directory.join("points.log"), &context)?;
            println!("{}", journal.status());
        }
        Command::Ingest { directory, batch } => {
            use std::io::Read;
            let _lock = runtime::JobLock::acquire(&directory.join("coordinator.lock"))?;
            let context = Context::load(&directory)?;
            let mut raw = Vec::new();
            fs::File::open(batch)?
                .take(store::MAX_BATCH_BYTES as u64 + 1)
                .read_to_end(&mut raw)?;
            let mut journal = store::Store::open(&directory.join("points.log"), &context)?;
            println!("{}", journal.ingest(&raw)?);
            journal.save_proof(&directory)?;
            println!("{}", journal.status());
        }
    }
    Ok(())
}
