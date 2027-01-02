mod protocol;
#[macro_use]
mod word_backend;
mod bn160;
mod char3;
#[cfg(feature = "char3-qpa")]
mod char3_qpa;
mod cluster;
#[cfg(feature = "cuda")]
mod cuda;
mod daily;
mod fixed;
mod general;
mod native;
mod native_model;
mod pairing;
mod runtime;
mod sieve;
mod sprint;
mod walk96;
mod wide;
mod wide96;

use clap::{Parser, Subcommand, ValueEnum};
use ecdlp_core::{
    curves::{canonical_message, validate_handle, CurveId},
    keygen::derive_public_key,
    rho::solve_parallel,
    small_curve::{get_small_curve, SmallPoint},
    verify::{sign_with_scalar, verify_signature},
};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Instant,
};

type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
const SCHEMA: &str = "ecdlp-participant/proof/v1";

#[derive(Parser)]
#[command(
    name = "ecdlp",
    version,
    about = "Verified CPU and optional NVIDIA CUDA participation in ecdlp.live"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Experimental native sieve components (not a complete NFS solver)
    Sieve {
        #[command(subcommand)]
        command: sieve::Command,
    },
    /// Shared GPU jobs, authenticated coordinator and outbound workers
    Cluster {
        #[command(subcommand)]
        command: cluster::Command,
    },
    /// Configure, run, and inspect opt-in daily participation
    Daily {
        #[command(subcommand)]
        command: daily::Command,
    },
    /// Wait for the next UTC round and attempt record-eligible small-curve proofs
    RecordSprint(sprint::Args),
    /// List every supported challenge and its automatic backend
    Curves,
    /// Cache the characteristic-three QPA generator logarithm before a daily beacon
    #[cfg(feature = "char3-qpa")]
    Char3Preload {
        #[arg(long, value_parser = parse_curve)]
        curve: String,
        #[arg(long)]
        field_logs: PathBuf,
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=256))]
        threads: Option<u16>,
    },
    /// Build a characteristic-three QPA factor base and cache its generator log
    #[cfg(feature = "char3-qpa")]
    Char3Prepare {
        #[arg(long, value_parser = parse_curve)]
        curve: String,
        #[arg(long)]
        field_logs: PathBuf,
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=256))]
        threads: Option<u16>,
    },
    /// Benchmark the native fixed-width engine with verified automorphism orbits
    BenchNative {
        #[arg(long, value_parser = parse_curve)]
        curve: String,
        #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..))]
        seconds: u64,
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=1024))]
        threads: Option<u16>,
        #[arg(long, value_enum, default_value = "endomorphism")]
        orbit: native::Orbit,
        /// Search in the native Tate-pairing image (supersingular curves only)
        #[arg(long)]
        mov: bool,
    },
    /// Diagnose an NVIDIA device and run hardware arithmetic and batch self-tests
    CudaCheck {
        #[arg(long, default_value_t = 0)]
        device: usize,
    },
    /// List NVIDIA GPU indices and capabilities without creating search contexts
    CudaDevices,
    /// Differential test of the Montgomery mul/sqr kernels (GPU PTX and CPU) against the reference
    #[cfg(feature = "cuda")]
    CudaMontDiff {
        /// GPU index; omit with --cpu-only to test only the portable CPU path
        #[arg(long, default_value_t = 0)]
        device: usize,
        #[arg(long)]
        cpu_only: bool,
        #[arg(long, default_value_t = 2_000_000)]
        pairs: usize,
        #[arg(long, default_value_t = 0x96)]
        seed: u64,
    },
    /// Experimental complete signed small-curve solve with a process-local GPU baby table
    #[cfg(feature = "cuda")]
    CudaBsgs(cuda::bsgs::Args),
    /// Experimental signed solves with reusable fixed-generator GPU walk preprocessing
    #[cfg(feature = "cuda")]
    CudaPrecomputed(cuda::precomp::Args),
    /// Build or verify a reusable public CUDA generator table before a beacon arrives
    #[cfg(feature = "cuda")]
    CudaPrepareTable(cuda::precomp::PrepareArgs),
    /// Retain stronger distinguished points in a new, validated CUDA-96 checkpoint
    #[cfg(feature = "cuda")]
    CudaRebase {
        source: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_parser = clap::value_parser!(u32).range(2..=30))]
        dp_bits: u32,
    },
    /// Bounded CUDA known-answer benchmark; includes CPU/device self-tests
    BenchCuda {
        #[arg(long, default_value = "ecdlp-80", value_parser = parse_curve)]
        curve: String,
        #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..))]
        seconds: u64,
        #[arg(long, default_value_t = 0)]
        device: usize,
        #[arg(long, default_value_t = 32768, value_parser = clap::value_parser!(u32).range(128..=262144))]
        gpu_threads: u32,
        /// Benchmark the ECDLP-80/96 negation-orbit kernel (the one daily ECDLP-96 solves use)
        #[arg(long)]
        negation_orbit: bool,
    },
    /// Solve and save a proof locally. Does not submit.
    Solve(SolveArgs),
    /// Verify a saved participant proof, including its drand beacon
    Verify { proof: PathBuf },
    /// Verify and submit an existing proof to https://ecdlp.live
    Submit { proof: PathBuf },
    /// Repeated known-answer solves, with correctness checks on every trial
    Bench {
        #[arg(long, default_value = "ecdlp-36", value_parser = parse_curve)]
        curve: String,
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=1024))]
        threads: Option<u16>,
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u16).range(1..=100))]
        trials: u16,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=30))]
        dp_bits: Option<u32>,
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
    /// Benchmark the actual 80-bit walk kernel for a bounded duration
    Bench80 {
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..))]
        seconds: u64,
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=1024))]
        threads: Option<u16>,
    },
    /// Bounded native-kernel benchmark for any challenge (no full-solve claim)
    BenchKernel {
        #[arg(long, value_parser = parse_curve)]
        curve: String,
        #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..))]
        seconds: u64,
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=1024))]
        threads: Option<u16>,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Backend {
    Auto,
    Generic,
    Cuda,
    Native,
    /// Native negation/cycle engine with specialized small-prime arithmetic
    Crandall,
    /// Experimental word-sized negation walk for ECDLP-80/96
    WordNegation,
    /// Word-sized walk that reconstructs coefficients only after a collision
    WordSeeded,
    /// Seed-replayed word walk over the point-negation quotient
    WordSeededNegation,
    Mov,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum GpuKernel {
    L2,
    Legacy,
}

#[derive(clap::Args)]
struct SolveArgs {
    #[arg(long, default_value = "ecdlp-52", value_parser = parse_curve)]
    curve: String,
    /// Competitor handle (required; no default identity)
    #[arg(long, value_parser = parse_handle)]
    handle: String,
    /// UTC date, defaults to today UTC
    #[arg(long)]
    date: Option<String>,
    /// A complete signed drand beacon JSON for offline operation
    #[arg(long)]
    beacon: Option<PathBuf>,
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..=1024))]
    threads: Option<u16>,
    /// Use the engine's tuned defaults unless benchmarking demonstrates a benefit
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=30))]
    dp_bits: Option<u32>,
    /// Never overwrites an existing proof
    #[arg(long)]
    out: Option<PathBuf>,
    /// Generic and 80/96-bit solve budget per invocation
    #[arg(long, default_value_t = 86400, value_parser = clap::value_parser!(u64).range(1..))]
    max_seconds: u64,
    /// Generic or 80/96-bit distinguished-point checkpoint (every five minutes)
    #[arg(long)]
    checkpoint: Option<PathBuf>,
    /// Select a CPU engine, supersingular MOV, or explicit NVIDIA CUDA (auto uses CPU)
    #[arg(long, value_enum, default_value = "auto")]
    backend: Backend,
    /// Certified SS logs or native characteristic-three QPA factor-base table (auto only)
    #[arg(long, conflicts_with_all = ["checkpoint", "dp_bits"])]
    field_logs: Option<PathBuf>,
    /// Certify field logs before fetching the specified round's signed beacon
    #[arg(long, requires = "field_logs")]
    preload_field_logs: bool,
    /// Maximum seconds for pre-beacon field-log certification
    #[arg(long, requires = "preload_field_logs", value_parser = clap::value_parser!(u64).range(1..=86400))]
    preload_seconds: Option<u64>,
    /// Maximum wait for the signed beacon after field logs have been preloaded
    #[arg(long, requires = "preload_field_logs", value_parser = clap::value_parser!(u64).range(1..=86400))]
    beacon_wait_seconds: Option<u64>,
    /// Certified relation-graph descent extension; requires --field-logs
    #[arg(long, requires = "field_logs")]
    log_extension: Option<PathBuf>,
    /// Prepared recursive workspace for unknown lift ideals; requires --field-logs
    #[arg(long, requires = "field_logs")]
    sieve_descent: Option<PathBuf>,
    /// Per-pairing smooth-lift trials; requires --field-logs
    #[arg(long, requires = "field_logs", value_parser = clap::value_parser!(u64).range(1..=crate::sieve::MAX_FIELD_TRIALS))]
    sieve_trials: Option<u64>,
    /// Orbit reduction for native curves and FourQ; endomorphism includes negation when applicable
    #[arg(long, value_enum, default_value = "endomorphism")]
    orbit: native::Orbit,
    /// NVIDIA device index, used with --backend cuda
    #[arg(long, default_value_t = 0)]
    device: usize,
    /// CUDA threads, each carrying eight walks (independent of CPU --threads)
    #[arg(long, default_value_t = 32768, value_parser = clap::value_parser!(u32).range(128..=131072))]
    gpu_threads: u32,
    /// Experimental CUDA walk kernel; legacy uses the same checkpoint and walk rule
    #[arg(long, value_enum, default_value = "l2")]
    gpu_kernel: GpuKernel,
    /// Opt-in BN-96 cubic/negation orbit for CUDA distinguished-point collisions
    #[arg(long)]
    cuda_cubic_orbit: bool,
    /// Opt-in ECDLP-64/80/96 negation orbit for CUDA distinguished-point collisions
    #[arg(long)]
    cuda_negation_orbit: bool,
    /// Fixed initial CUDA walks for matched offline signed-solve comparisons
    #[arg(long)]
    cuda_walk_nonce: Option<u64>,
    /// Generic/CUDA backend's distinguished-point storage cap
    #[arg(long, default_value_t = 1000000, value_parser = clap::value_parser!(u32).range(1..=4000000))]
    max_points: u32,
}

fn parse_curve(s: &str) -> std::result::Result<String, String> {
    if s == bn160::ID || char3::parameters(s).is_some() || CurveId::from_str(s).is_some() {
        Ok(s.into())
    } else {
        Err("unknown challenge; use `curves` to list supported IDs".into())
    }
}
fn parse_handle(s: &str) -> std::result::Result<String, String> {
    if validate_handle(s) {
        Ok(s.into())
    } else {
        Err("handle must be 1–15 ASCII letters, digits or underscores".into())
    }
}
fn thread_count(threads: Option<u16>) -> usize {
    threads.map(usize::from).unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    })
}
fn solve_cpu_threads(threads: Option<u16>, field_logs: bool) -> Result<usize> {
    if !field_logs {
        return Ok(thread_count(threads));
    }
    let threads = threads.map_or(1, usize::from);
    if !(1..=256).contains(&threads) {
        return Err("field-log algebra supports between one and 256 CPU workers".into());
    }
    Ok(threads)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    schema: String,
    curve_id: String,
    handle: String,
    beacon: Beacon,
    public_key_compressed: String,
    message: String,
    signature_hex: String,
    compute_ms: u64,
    total_ops: u64,
    threads: usize,
    engine_revision: String,
}
const ENGINE_REVISION: &str = "07a74e0560607149c665a9707ae038b182574a82";

fn verify(proof: &Proof) -> Result<()> {
    if proof.schema != SCHEMA {
        return Err("unsupported proof schema".into());
    }
    if let Some(params) = char3::parameters(&proof.curve_id) {
        parse_handle(&proof.handle)?;
        validate_daily_round(proof.beacon.round)?;
        verify_beacon(&proof.beacon)?;
        let randomness = randomness_bytes(&proof.beacon.randomness)?;
        let (target, _) = params.target(proof.beacon.round, &randomness)?;
        if hex::encode(target.compressed(params)) != proof.public_key_compressed {
            return Err("public key mismatch".into());
        }
        let message = format!(
            "ecdlp.live|v1|{}|{}|{}",
            proof.curve_id, proof.beacon.round, proof.handle
        );
        if proof.message != message {
            return Err("canonical message mismatch".into());
        }
        return params.verify_signature(
            target,
            message.as_bytes(),
            &hex::decode(&proof.signature_hex)?,
        );
    }
    if proof.curve_id == bn160::ID {
        parse_handle(&proof.handle)?;
        validate_daily_round(proof.beacon.round)?;
        verify_beacon(&proof.beacon)?;
        let randomness = randomness_bytes(&proof.beacon.randomness)?;
        let target = bn160::target(proof.beacon.round, &randomness)?;
        if hex::encode(bn160::compressed(&target)?) != proof.public_key_compressed {
            return Err("public key mismatch".into());
        }
        let message = format!(
            "ecdlp.live|v1|{}|{}|{}",
            proof.curve_id, proof.beacon.round, proof.handle
        );
        if proof.message != message {
            return Err("canonical message mismatch".into());
        }
        return bn160::verify(
            &target,
            message.as_bytes(),
            &hex::decode(&proof.signature_hex)?,
        );
    }
    parse_curve(&proof.curve_id)?;
    parse_handle(&proof.handle)?;
    validate_daily_round(proof.beacon.round)?;
    verify_beacon(&proof.beacon)?;
    let randomness = randomness_bytes(&proof.beacon.randomness)?;
    let cid = CurveId::from_str(&proof.curve_id).ok_or("unknown curve")?;
    let result = verify_signature(
        cid,
        proof.beacon.round,
        &randomness,
        &proof.handle,
        &proof.signature_hex,
    )?;
    // The signature verifier already derived the beacon-bound target and
    // canonical message. Reuse those checked values instead of deriving both
    // again on the latency-sensitive proof path.
    if result.public_key.compressed_hex != proof.public_key_compressed {
        return Err("public key mismatch".into());
    }
    if result.message != proof.message {
        return Err("canonical message mismatch".into());
    }
    if !result.valid {
        return Err(format!("signature verification failed: {:?}", result.error).into());
    }
    Ok(())
}

// Own the checked proof so record-sprint can save it and submit it without
// repeating the full beacon, key-derivation and signature verification.
struct VerifiedProof(Proof);

impl VerifiedProof {
    fn new(proof: Proof) -> Result<Self> {
        verify(&proof)?;
        Ok(Self(proof))
    }

    fn proof(&self) -> &Proof {
        &self.0
    }
}

// create_new prevents accidental overwrite, including when two solvers finish together.
// A failed/interrupted write can leave an incomplete file, which verify/submit rejects.
fn save_new(path: &Path, value: &impl Serialize) -> Result<()> {
    save_new_bytes(path, serde_json::to_vec_pretty(value)?)
}

fn save_new_bytes(path: &Path, bytes: Vec<u8>) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(&bytes)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    runtime::sync_parent(path)?;
    Ok(())
}

fn read_proof(path: &Path) -> Result<Proof> {
    // Bound untrusted local inputs before allocating or parsing.
    Ok(serde_json::from_str(&read_bounded(path)?)?)
}

fn ss68_auto_mov(checkpoint: Option<&Path>, native_path: &Path, mov_path: &Path) -> Result<bool> {
    let existing = if let Some(path) = checkpoint {
        path.exists().then_some(path)
    } else {
        match (native_path.exists(), mov_path.exists()) {
            (true, true) => {
                return Err(
                    "both native and MOV SS-68 checkpoints exist; choose --checkpoint explicitly"
                        .into(),
                );
            }
            (true, false) => Some(native_path),
            (false, true) => Some(mov_path),
            (false, false) => None,
        }
    };
    match existing {
        None => Ok(true),
        Some(path) => match native::checkpoint_representation(path)?.as_str() {
            "weierstrass" => Ok(false),
            "tate-fp2" => Ok(true),
            _ => Err("unsupported SS-68 checkpoint representation".into()),
        },
    }
}

fn solve_char3(args: SolveArgs, params: &'static char3::Parameters) -> Result<()> {
    if !matches!(args.backend, Backend::Auto | Backend::Generic) {
        return Err("characteristic-three curves currently support auto or generic CPU rho".into());
    }
    if args.field_logs.is_some() && !matches!(args.backend, Backend::Auto) {
        return Err("characteristic-three QPA requires --backend auto".into());
    }
    if args.log_extension.is_some()
        || args.sieve_descent.is_some()
        || args.sieve_trials.is_some()
        || args.cuda_cubic_orbit
        || args.cuda_negation_orbit
        || args.cuda_walk_nonce.is_some()
        || args.gpu_kernel != GpuKernel::L2
        || args.device != 0
        || args.gpu_threads != 32768
        || args.orbit != native::Orbit::Endomorphism
    {
        return Err(
            "characteristic-three curves do not support sieve, CUDA or orbit options".into(),
        );
    }
    if args.preload_field_logs && (args.field_logs.is_none() || args.date.is_none()) {
        return Err("characteristic-three preloading requires --field-logs and --date".into());
    }
    if args.preload_seconds.is_some() {
        return Err("characteristic-three preloading has no timed preparation phase".into());
    }
    let round = daily_round(args.date.as_deref())?;
    let path = args.out.unwrap_or_else(|| {
        PathBuf::from(format!("proofs/{}-{round}-{}.json", params.id, args.handle))
    });
    let threads = thread_count(args.threads);
    // Prearm before the signed beacon exists. The proof lock prevents the
    // ordinary daily runner from starting a duplicate target search.
    let warm_lock = if args.preload_field_logs {
        #[cfg(feature = "char3-qpa")]
        {
            if path.exists() {
                return Err(
                    format!("{} already exists; verify or submit it", path.display()).into(),
                );
            }
            let lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?;
            if path.exists() {
                return Err(
                    format!("{} already exists; verify or submit it", path.display()).into(),
                );
            }
            char3_qpa::preload(
                params,
                args.field_logs.as_deref().ok_or("missing field logs")?,
                threads,
            )?;
            Some(lock)
        }
        #[cfg(not(feature = "char3-qpa"))]
        {
            return Err("this build lacks native characteristic-three QPA support".into());
        }
    } else {
        None
    };
    let beacon: Beacon = match &args.beacon {
        Some(path) => serde_json::from_str(&read_bounded(path)?)?,
        None if args.preload_field_logs => {
            daily::obtain_beacon(round, args.beacon_wait_seconds.unwrap_or(1200))?
        }
        None => fetch_beacon(round)?,
    };
    if beacon.round != round {
        return Err(format!(
            "beacon round {} differs from requested daily round {round}",
            beacon.round
        )
        .into());
    }
    validate_daily_round(round)?;
    verify_beacon(&beacon)?;
    let randomness = randomness_bytes(&beacon.randomness)?;
    let (target, _) = params.target(round, &randomness)?;
    if path.exists() {
        return Err(format!("{} already exists; verify or submit it", path.display()).into());
    }
    let _proof_lock = match warm_lock {
        Some(lock) => lock,
        None => runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?,
    };
    if path.exists() {
        return Err(format!("{} already exists; verify or submit it", path.display()).into());
    }
    let checkpoint = args.checkpoint.unwrap_or_else(|| {
        PathBuf::from(format!("checkpoints/{}-{round}-generic.json", params.id))
    });
    eprintln!(
        "Verified beacon. Solving {}, round {round}, handle {}, {threads} CPU threads, {}.",
        params.id,
        args.handle,
        if args.field_logs.is_some() {
            "native QPA"
        } else {
            "generic rho"
        }
    );
    let stats = if let Some(table) = args.field_logs.as_deref() {
        #[cfg(feature = "char3-qpa")]
        {
            let started = Instant::now();
            let scalar = char3_qpa::solve(params, target, table, threads)?;
            general::Stats {
                scalar: Some(scalar),
                ops: 0, // QPA does not count original-curve group operations.
                dps: 0,
                compute_ms: started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                reason: "solved",
            }
        }
        #[cfg(not(feature = "char3-qpa"))]
        {
            let _ = table;
            return Err("this build lacks native characteristic-three QPA support".into());
        }
    } else {
        general::solve_char3(
            params,
            target,
            general::Options {
                threads,
                dp_bits: args.dp_bits.unwrap_or(28),
                seed: round,
                seconds: args.max_seconds,
                max_points: args.max_points as usize,
                checkpoint: Some(&checkpoint),
            },
        )?
    };
    let scalar = stats.scalar.ok_or_else(|| {
        format!(
            "generic characteristic-three solver stopped: {}; {} ops, {} DPs; checkpoint {}",
            stats.reason,
            stats.ops,
            stats.dps,
            checkpoint.display()
        )
    })?;
    if char3::scalar_mul(params.generator(), &scalar, params) != Some(target) {
        return Err("recovered scalar failed d*G == Q".into());
    }
    let message = format!("ecdlp.live|v1|{}|{round}|{}", params.id, args.handle);
    let proof = Proof {
        schema: SCHEMA.into(),
        curve_id: params.id.into(),
        handle: args.handle,
        beacon,
        public_key_compressed: hex::encode(target.compressed(params)),
        message: message.clone(),
        signature_hex: hex::encode(params.sign_with_scalar(&scalar, message.as_bytes())?),
        compute_ms: stats.compute_ms,
        total_ops: stats.ops,
        threads,
        engine_revision: format!(
            "{ENGINE_REVISION}+{}",
            if args.field_logs.is_some() {
                "char3-qpa-gevermann-7f046cb-v1"
            } else {
                "char3-generic-rho-v1"
            }
        ),
    };
    verify(&proof)?;
    save_new(&path, &proof)?;
    println!(
        "Saved verified proof: {} ({:.3}s, {} ops)",
        path.display(),
        stats.compute_ms as f64 / 1000.,
        stats.ops
    );
    Ok(())
}

fn solve_bn160(args: SolveArgs) -> Result<()> {
    if !matches!(args.backend, Backend::Auto | Backend::Generic) {
        return Err("BN-160 currently supports auto or generic CPU rho".into());
    }
    if args.field_logs.is_some()
        || args.preload_field_logs
        || args.log_extension.is_some()
        || args.sieve_descent.is_some()
        || args.sieve_trials.is_some()
        || args.cuda_cubic_orbit
        || args.cuda_negation_orbit
        || args.cuda_walk_nonce.is_some()
        || args.gpu_kernel != GpuKernel::L2
        || args.device != 0
        || args.gpu_threads != 32768
        || args.orbit != native::Orbit::Endomorphism
    {
        return Err("BN-160 does not support sieve, CUDA or orbit options".into());
    }
    let round = daily_round(args.date.as_deref())?;
    let beacon: Beacon = match &args.beacon {
        Some(path) => serde_json::from_str(&read_bounded(path)?)?,
        None => fetch_beacon(round)?,
    };
    if beacon.round != round {
        return Err(format!(
            "beacon round {} differs from requested daily round {round}",
            beacon.round
        )
        .into());
    }
    validate_daily_round(round)?;
    verify_beacon(&beacon)?;
    let randomness = randomness_bytes(&beacon.randomness)?;
    let target = bn160::target(round, &randomness)?;
    let path = args.out.unwrap_or_else(|| {
        PathBuf::from(format!("proofs/{}-{round}-{}.json", bn160::ID, args.handle))
    });
    if path.exists() {
        return Err(format!("{} already exists; verify or submit it", path.display()).into());
    }
    let _proof_lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?;
    if path.exists() {
        return Err(format!("{} already exists; verify or submit it", path.display()).into());
    }
    let checkpoint = args.checkpoint.unwrap_or_else(|| {
        PathBuf::from(format!("checkpoints/{}-{round}-generic.json", bn160::ID))
    });
    let threads = thread_count(args.threads);
    eprintln!(
        "Verified beacon. Solving {}, round {round}, handle {}, {threads} CPU threads.",
        bn160::ID,
        args.handle
    );
    let stats = general::solve_bn160(
        target.clone(),
        general::Options {
            threads,
            dp_bits: args.dp_bits.unwrap_or(28),
            seed: round,
            seconds: args.max_seconds,
            max_points: args.max_points as usize,
            checkpoint: Some(&checkpoint),
        },
    )?;
    let scalar = stats.scalar.ok_or_else(|| {
        format!(
            "generic BN-160 solver stopped: {}; {} ops, {} DPs; checkpoint {}",
            stats.reason,
            stats.ops,
            stats.dps,
            checkpoint.display()
        )
    })?;
    let curve = bn160::curve();
    if curve.scalar_mul_raw(&curve.generator(), &scalar) != target {
        return Err("recovered scalar failed d*G == Q".into());
    }
    let message = format!("ecdlp.live|v1|{}|{round}|{}", bn160::ID, args.handle);
    let proof = Proof {
        schema: SCHEMA.into(),
        curve_id: bn160::ID.into(),
        handle: args.handle,
        beacon,
        public_key_compressed: hex::encode(bn160::compressed(&target)?),
        message: message.clone(),
        signature_hex: hex::encode(bn160::sign(&scalar, message.as_bytes())?),
        compute_ms: stats.compute_ms,
        total_ops: stats.ops,
        threads,
        engine_revision: format!("{ENGINE_REVISION}+bn160-generic-rho-v1"),
    };
    verify(&proof)?;
    save_new(&path, &proof)?;
    println!(
        "Saved verified proof: {} ({:.3}s, {} ops)",
        path.display(),
        stats.compute_ms as f64 / 1000.,
        stats.ops
    );
    Ok(())
}

fn solve(args: SolveArgs) -> Result<()> {
    if let Some(params) = char3::parameters(&args.curve) {
        return solve_char3(args, params);
    }
    if args.curve == bn160::ID {
        return solve_bn160(args);
    }
    let SolveArgs {
        curve,
        handle,
        date,
        beacon: beacon_path,
        threads,
        dp_bits,
        out,
        max_seconds,
        checkpoint,
        backend,
        field_logs,
        preload_field_logs,
        preload_seconds,
        beacon_wait_seconds,
        log_extension,
        sieve_descent,
        sieve_trials,
        max_points,
        device,
        gpu_threads,
        gpu_kernel,
        cuda_cubic_orbit,
        cuda_negation_orbit,
        cuda_walk_nonce,
        orbit,
    } = args;
    if gpu_kernel != GpuKernel::L2 && !matches!(backend, Backend::Cuda) {
        return Err("--gpu-kernel legacy requires --backend cuda".into());
    }
    if cuda_cubic_orbit
        && (!matches!(backend, Backend::Cuda) || curve != "bn-96" || gpu_kernel != GpuKernel::L2)
    {
        return Err(
            "--cuda-cubic-orbit requires --curve bn-96 --backend cuda --gpu-kernel l2".into(),
        );
    }
    if cuda_negation_orbit
        && (!matches!(backend, Backend::Cuda)
            || !matches!(curve.as_str(), "ecdlp-64" | "ecdlp-80" | "ecdlp-96")
            || gpu_kernel != GpuKernel::L2)
    {
        return Err("--cuda-negation-orbit requires --curve ecdlp-64|ecdlp-80|ecdlp-96 --backend cuda --gpu-kernel l2".into());
    }
    if cuda_cubic_orbit && cuda_negation_orbit {
        return Err("choose one CUDA orbit mode".into());
    }
    if cuda_walk_nonce.is_some()
        && (!matches!(backend, Backend::Cuda)
            || beacon_path.is_none()
            || checkpoint.is_some()
            || out.is_none())
    {
        return Err("--cuda-walk-nonce requires --backend cuda, --beacon, --out and no --checkpoint; offline matched runs must start fresh".into());
    }
    if matches!(backend, Backend::Cuda) {
        require_cuda()?;
    }
    let threads = solve_cpu_threads(threads, field_logs.is_some())?;
    if matches!(backend, Backend::Native)
        && !native::supported(CurveId::from_str(&curve).ok_or("unknown curve")?)
    {
        return Err("this curve requires --backend auto or generic".into());
    }
    if matches!(backend, Backend::Crandall)
        && !native::crandall_supported(CurveId::from_str(&curve).ok_or("unknown curve")?)
    {
        return Err(
            "Crandall CPU supports ECDLP-36/52/64/80/96 and SS-36/52 in 64-bit builds".into(),
        );
    }
    if matches!(
        backend,
        Backend::WordNegation | Backend::WordSeeded | Backend::WordSeededNegation
    ) && !matches!(
        CurveId::from_str(&curve),
        Some(CurveId::Ecdlp80 | CurveId::Ecdlp96)
    ) {
        return Err("word backends support ECDLP-80 and ECDLP-96 only".into());
    }
    if field_logs.is_some()
        && (!matches!(backend, Backend::Auto)
            || !matches!(
                curve.as_str(),
                "ss-36" | "ss-52" | "ss-128" | "ss-192" | "ss-256"
            )
            || max_seconds > 86400)
    {
        return Err(
            "--field-logs requires an SS curve, --backend auto and --max-seconds at most 86400"
                .into(),
        );
    }
    let curve = curve.as_str();
    let round = daily_round(date.as_deref())?;
    if preload_field_logs && date.is_none() {
        return Err("--preload-field-logs requires an explicit --date".into());
    }
    let cid = CurveId::from_str(curve).ok_or("unknown curve")?;
    let path =
        out.unwrap_or_else(|| PathBuf::from(format!("proofs/{curve}-{round}-{handle}.json")));
    if preload_field_logs && path.exists() {
        return Err(format!(
            "{} already exists; verify or submit that proof",
            path.display()
        )
        .into());
    }
    // Hold the same proof lock that the daily runner probes. Its fallback
    // solver may start after midnight, but cannot duplicate a warm search.
    let warm_lock = if preload_field_logs {
        Some(runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?)
    } else {
        None
    };
    let preloaded = if preload_field_logs {
        if path.exists() {
            return Err(format!("{} already exists; verify or submit it", path.display()).into());
        }
        Some(sieve::prepare_curve(
            cid,
            sieve::FieldSearch {
                logs: field_logs.as_deref().ok_or("missing field logs")?,
                extension: log_extension.as_deref(),
                descent_directory: sieve_descent.as_deref(),
                trials: sieve_trials.unwrap_or(100000),
                seed: round,
                seconds: preload_seconds.unwrap_or(600),
                threads,
            },
        )?)
    } else {
        None
    };
    let beacon: Beacon = match beacon_path {
        Some(path) => serde_json::from_str(&read_bounded(&path)?)?,
        None if preload_field_logs => {
            daily::obtain_beacon_checked(round, beacon_wait_seconds.unwrap_or(1200), || {
                preloaded
                    .as_ref()
                    .is_some_and(sieve::PreparedCurve::stopped)
            })?
        }
        None => fetch_beacon(round)?,
    };
    if beacon.round != round {
        return Err(format!("beacon round {} differs from requested daily round {round}; supply --date for offline historical runs", beacon.round).into());
    }
    validate_daily_round(round)?;
    verify_beacon(&beacon)?;
    let pk = derive_public_key(cid, round, &randomness_bytes(&beacon.randomness)?)?;
    if path.exists() {
        return Err(format!(
            "{} already exists; verify or submit that proof, or choose another --out",
            path.display()
        )
        .into());
    }
    let _proof_lock = match warm_lock {
        Some(lock) => lock,
        None => runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?,
    };
    if path.exists() {
        return Err(format!("{} already exists; verify or submit it", path.display()).into());
    }
    if field_logs.is_some() {
        eprintln!("Verified beacon. Solving {curve}, round {round}, handle {handle}, native certified smooth-lift search.");
    } else if matches!(backend, Backend::Cuda) {
        eprintln!("Verified beacon. Solving {curve}, round {round}, handle {handle}, CUDA device {device}, {gpu_threads} GPU threads.");
    } else {
        eprintln!("Verified beacon. Solving {curve}, round {round}, handle {handle}, {threads} CPU threads.");
    }
    let start = Instant::now();
    let use_sieve = field_logs.is_some();
    let use_cuda = matches!(backend, Backend::Cuda);
    let use_mov = matches!(backend, Backend::Mov)
        || (matches!(backend, Backend::Auto)
            && cid == CurveId::Ss68
            && ss68_auto_mov(
                checkpoint.as_deref(),
                &PathBuf::from(format!("checkpoints/{curve}-{round}-native-{orbit:?}.json")),
                &PathBuf::from(format!("checkpoints/{curve}-{round}-mov-{orbit:?}.json")),
            )?);
    let use_crandall = matches!(backend, Backend::Crandall);
    let use_word_negation = matches!(backend, Backend::WordNegation);
    let use_word_seeded = matches!(backend, Backend::WordSeeded);
    let use_word_seeded_negation = matches!(backend, Backend::WordSeededNegation);
    let use_native = matches!(backend, Backend::Native | Backend::Mov | Backend::Crandall)
        || (matches!(backend, Backend::Auto)
            && native::supported(cid)
            && get_small_curve(cid).is_none()
            && !matches!(cid, CurveId::Ecdlp80 | CurveId::Ecdlp96));
    let use_generic = !use_cuda
        && !use_native
        && (matches!(backend, Backend::Generic)
            || (get_small_curve(cid).is_none()
                && !matches!(cid, CurveId::Ecdlp80 | CurveId::Ecdlp96)));
    let (scalar_hex, total_ops, compute_ms) = if let Some(directory) = field_logs {
        let group = general::Group::for_curve(cid);
        let target = group.target(&pk)?;
        let scalar = if let Some(prepared) = preloaded {
            prepared.solve(&target, Some(max_seconds))?
        } else {
            sieve::solve_curve(
                cid,
                &target,
                sieve::FieldSearch {
                    logs: &directory,
                    extension: log_extension.as_deref(),
                    descent_directory: sieve_descent.as_deref(),
                    trials: sieve_trials.unwrap_or(100000),
                    seed: round,
                    seconds: max_seconds,
                    threads,
                },
            )?
        };
        if group.scale(&group.generator(), &scalar) != target {
            return Err("sieve scalar failed original curve verification".into());
        }
        let width = cid.spec().sig_bytes;
        (
            format!("{:0>width$}", scalar.to_str_radix(16)),
            0,
            start.elapsed().as_millis() as u64,
        )
    } else if use_cuda {
        solve_cuda(
            cid,
            &pk,
            CudaSettings {
                device,
                gpu_threads,
                legacy_kernel: gpu_kernel == GpuKernel::Legacy,
                cubic_orbit: cuda_cubic_orbit,
                negation_orbit: cuda_negation_orbit,
                walk_nonce: cuda_walk_nonce,
                dp_bits,
                seed: round,
                seconds: max_seconds,
                max_points,
                checkpoint,
            },
        )?
    } else if use_native {
        let group = general::Group::for_curve(cid);
        let target = group.target(&pk)?;
        let engine_name = if use_mov {
            "mov"
        } else if use_crandall {
            "crandall"
        } else {
            "native"
        };
        let path = checkpoint.unwrap_or_else(|| {
            PathBuf::from(format!(
                "checkpoints/{curve}-{round}-{engine_name}-{orbit:?}.json"
            ))
        });
        let solve_engine = if use_mov {
            native::solve_mov
        } else if use_crandall {
            native::solve_crandall
        } else {
            native::solve
        };
        let stats = solve_engine(
            cid,
            &target,
            native::Options {
                threads,
                dp_bits: dp_bits.unwrap_or(match group.order().bits() {
                    0..=36 => 6,
                    37..=52 => 12,
                    53..=64 => 16,
                    65..=80 => 22,
                    _ => 30,
                }),
                seed: round,
                seconds: max_seconds,
                max_points: max_points as usize,
                checkpoint: Some(&path),
                orbit,
            },
        )?;
        let scalar = stats.scalar.ok_or_else(|| {
            format!(
                "native solver stopped: {}; {} ops, {} DPs; checkpoint {}",
                stats.reason,
                stats.ops,
                stats.dps,
                path.display()
            )
        })?;
        if group.scale(&group.generator(), &scalar) != target {
            return Err("native scalar failed d*G == Q".into());
        }
        let width = cid.spec().sig_bytes;
        (
            format!("{:0>width$}", scalar.to_str_radix(16)),
            stats.ops,
            stats.compute_ms,
        )
    } else if use_generic {
        let group = general::Group::for_curve(cid);
        let target = group.target(&pk)?;
        let fourq_negation = cid == CurveId::FourQ && orbit != native::Orbit::None;
        let checkpoint = checkpoint.unwrap_or_else(|| {
            let engine = if fourq_negation {
                "fourq-negation"
            } else {
                "generic"
            };
            PathBuf::from(format!("checkpoints/{curve}-{round}-{engine}.json"))
        });
        let solver = if fourq_negation {
            general::solve_fourq_negating
        } else {
            general::solve
        };
        let stats = solver(
            cid,
            &target,
            general::Options {
                threads,
                dp_bits: dp_bits.unwrap_or(18),
                seed: round,
                seconds: max_seconds,
                max_points: max_points as usize,
                checkpoint: Some(&checkpoint),
            },
        )?;
        let d = stats.scalar.ok_or_else(|| {
            format!(
                "generic solver stopped: {}; {} ops, {} DPs; checkpoint {}",
                stats.reason,
                stats.ops,
                stats.dps,
                checkpoint.display()
            )
        })?;
        if group.scale(&group.generator(), &d) != target {
            return Err("recovered scalar failed d*G == Q".into());
        }
        let width = cid.spec().sig_bytes / 2;
        (
            format!("{:0>width$}", d.to_str_radix(16), width = width * 2),
            stats.ops,
            stats.compute_ms,
        )
    } else if cid == CurveId::Ecdlp96 {
        let q = wide96::Point::Affine(
            u128::from_str_radix(&pk.x_hex, 16)?,
            u128::from_str_radix(pk.y_hex.as_ref().ok_or("missing y")?, 16)?,
        );
        let checkpoint = checkpoint.unwrap_or_else(|| {
            PathBuf::from(if use_word_negation {
                format!("checkpoints/{curve}-{round}-neg.bin")
            } else if use_word_seeded {
                format!("checkpoints/{curve}-{round}-seeded.bin")
            } else if use_word_seeded_negation {
                format!("checkpoints/{curve}-{round}-seeded-neg.bin")
            } else {
                format!("checkpoints/{curve}-{round}.bin")
            })
        });
        let options = wide96::Options {
            threads,
            dp_bits: dp_bits.unwrap_or(26),
            seed: round,
            seconds: max_seconds,
            checkpoint: Some(&checkpoint),
        };
        let stats = if use_word_negation {
            wide96::solve_negating(q, options)?
        } else if use_word_seeded {
            wide96::solve_seeded(q, options)?
        } else if use_word_seeded_negation {
            wide96::solve_seeded_negating(q, options)?
        } else {
            wide96::solve(q, options)?
        };
        let d = stats.scalar.ok_or_else(|| {
            format!(
                "solve budget expired; {} ops, {} DPs saved in {}",
                stats.ops,
                stats.dps,
                checkpoint.display()
            )
        })?;
        if wide96::point_mul(wide96::G, d) != q {
            return Err("96-bit scalar failed d*G == Q".into());
        }
        (format!("{d:024x}"), stats.ops, stats.compute_ms)
    } else if cid == CurveId::Ecdlp80 {
        let q = wide::Point::Affine(
            u128::from_str_radix(&pk.x_hex, 16)?,
            u128::from_str_radix(pk.y_hex.as_ref().ok_or("missing y")?, 16)?,
        );
        let checkpoint = checkpoint.unwrap_or_else(|| {
            PathBuf::from(if use_word_negation {
                format!("checkpoints/{curve}-{round}-neg.bin")
            } else if use_word_seeded {
                format!("checkpoints/{curve}-{round}-seeded.bin")
            } else if use_word_seeded_negation {
                format!("checkpoints/{curve}-{round}-seeded-neg.bin")
            } else {
                format!("checkpoints/{curve}-{round}.bin")
            })
        });
        let options = wide::Options {
            threads,
            dp_bits: dp_bits.unwrap_or(22),
            seed: round,
            seconds: max_seconds,
            checkpoint: Some(&checkpoint),
        };
        let stats = if use_word_negation {
            wide::solve_negating(q, options)?
        } else if use_word_seeded {
            wide::solve_seeded(q, options)?
        } else if use_word_seeded_negation {
            wide::solve_seeded_negating(q, options)?
        } else {
            wide::solve(q, options)?
        };
        let d = stats.scalar.ok_or_else(|| {
            format!(
                "solve budget expired; {} ops, {} DPs saved in {}. Run the same command to resume",
                stats.ops,
                stats.dps,
                checkpoint.display()
            )
        })?;
        if wide::point_mul(wide::G, d) != q {
            return Err("80-bit recovered scalar failed d*G == Q".into());
        }
        (format!("{d:020x}"), stats.ops, stats.compute_ms)
    } else {
        if checkpoint.is_some() {
            return Err(
                "optimized small-curve backend has no checkpoints; use --backend generic".into(),
            );
        }
        let sc = get_small_curve(cid).ok_or("unsupported CPU curve")?;
        let qx = sc.decode_coord(&hex::decode(&pk.x_hex)?)?;
        let qy = sc.decode_coord(&hex::decode(
            pk.y_hex.as_ref().ok_or("missing y coordinate")?,
        )?)?;
        let last = Arc::new(AtomicU64::new(0));
        let progress = Arc::new(move |ops: u64, dps: u64| {
            let ms = start.elapsed().as_millis() as u64;
            let previous = last.load(Ordering::Relaxed);
            if ms.saturating_sub(previous) >= 1000
                && last
                    .compare_exchange(previous, ms, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
            {
                eprintln!(
                    "{:.1}s | {:.2} M ops/s | {dps} distinguished points",
                    ms as f64 / 1000.,
                    ops as f64 / (ms as f64 * 1000.)
                );
            }
        });
        // Round-derived seeds make single-thread replay possible without exposing scalar material.
        let stats = solve_parallel(sc, qx, qy, threads, dp_bits, round, Some(progress));
        if sc.scalar_mul(sc.generator(), stats.scalar) != SmallPoint::Affine(qx, qy) {
            return Err("recovered scalar failed d*G == Q".into());
        }
        (
            hex::encode(sc.encode_coord(stats.scalar)),
            stats.total_ops,
            start.elapsed().as_millis() as u64,
        )
    };
    let signature = sign_with_scalar(cid, round, &handle, &scalar_hex)?;
    let message = canonical_message(cid, round, &handle);
    let proof = Proof {
        schema: SCHEMA.into(),
        curve_id: curve.into(),
        handle,
        beacon,
        public_key_compressed: pk.compressed_hex,
        message,
        signature_hex: signature,
        compute_ms,
        total_ops,
        threads: if use_cuda {
            gpu_threads as usize
        } else {
            threads
        },
        engine_revision: if use_sieve {
            format!("{ENGINE_REVISION}+tate-quartic-smooth-lift-v1")
        } else if use_cuda {
            if cuda_cubic_orbit {
                format!("{ENGINE_REVISION}+cuda-mont96-v2+cubic-orbit-v4")
            } else if cuda_negation_orbit {
                format!("{ENGINE_REVISION}+cuda-mont96-v2+negation-orbit-v2")
            } else if gpu_kernel == GpuKernel::Legacy {
                format!("{ENGINE_REVISION}+cuda-mont96-v2+legacy")
            } else {
                format!("{ENGINE_REVISION}+cuda-mont96-v2")
            }
        } else if use_native {
            let engine = if use_mov {
                "native-mov-fp2-v1"
            } else if use_crandall {
                "native-crandall-rho-v1"
            } else {
                "native-montgomery-rho-v1"
            };
            format!("{ENGINE_REVISION}+{engine}+{orbit:?}")
        } else if use_generic {
            if cid == CurveId::FourQ && orbit != native::Orbit::None {
                format!("{ENGINE_REVISION}+generic-fourq-negation-v1")
            } else {
                format!("{ENGINE_REVISION}+generic-rho-v1")
            }
        } else if use_word_negation {
            format!("{ENGINE_REVISION}+crandall-word-negation-v2")
        } else if use_word_seeded {
            format!("{ENGINE_REVISION}+crandall-word-seeded-v1")
        } else if use_word_seeded_negation {
            format!("{ENGINE_REVISION}+crandall-word-seeded-negation-v1")
        } else if matches!(cid, CurveId::Ecdlp80 | CurveId::Ecdlp96) {
            format!("{ENGINE_REVISION}+crandall-word-v2")
        } else {
            ENGINE_REVISION.into()
        },
    };
    verify(&proof)?;
    save_new(&path, &proof)?;
    if use_sieve {
        println!(
            "Saved verified proof: {} ({:.3}s, including certified precomputation replay)",
            path.display(),
            compute_ms as f64 / 1000.
        );
    } else {
        println!(
            "Saved verified proof: {} ({:.3}s, {:.2} M ops/s)",
            path.display(),
            compute_ms as f64 / 1000.,
            total_ops as f64 / (compute_ms as f64 / 1000.).max(1e-6) / 1e6
        );
    }
    Ok(())
}

fn bench(
    curve: &str,
    threads: Option<u16>,
    trials: u16,
    dp_bits: Option<u32>,
    seed: u64,
) -> Result<()> {
    let cid = CurveId::from_str(curve).ok_or("unknown curve")?;
    let sc =
        get_small_curve(cid).ok_or("use bench-kernel for bounded benchmarks of larger curves")?;
    let threads = thread_count(threads);
    let mut reports = Vec::new();
    for trial in 0..trials {
        let trial_seed = seed.wrapping_add(u64::from(trial));
        let secret = (ecdlp_core::rho::SplitMix64::new(trial_seed).next_u64() % (sc.n - 1)) + 1;
        let SmallPoint::Affine(qx, qy) = sc.scalar_mul(sc.generator(), secret) else {
            return Err("unexpected identity".into());
        };
        let start = Instant::now();
        let stats = solve_parallel(sc, qx, qy, threads, dp_bits, trial_seed, None);
        let seconds = start.elapsed().as_secs_f64();
        if stats.scalar != secret
            || sc.scalar_mul(sc.generator(), stats.scalar) != SmallPoint::Affine(qx, qy)
        {
            return Err("benchmark known-answer failure".into());
        }
        eprintln!(
            "Trial {}/{}: {:.3}s, {:.2} M ops/s, verified",
            trial + 1,
            trials,
            seconds,
            stats.total_ops as f64 / seconds / 1e6
        );
        reports.push(serde_json::json!({"seed":trial_seed,"seconds":seconds,"ops":stats.total_ops,"ops_per_second":stats.total_ops as f64 / seconds,"distinguished_points":stats.total_dps}));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(
            &serde_json::json!({"curve":curve,"threads":threads,"dp_bits":dp_bits,"engine_revision":ENGINE_REVISION,"trials":reports,"verified":true,"arch":std::env::consts::ARCH,"os":std::env::consts::OS})
        )?
    );
    Ok(())
}

fn submit(proof: &Proof) -> Result<()> {
    println!("Accepted: {}", submit_receipt(proof)?);
    Ok(())
}

fn submit_receipt(proof: &Proof) -> Result<serde_json::Value> {
    submit_receipt_at(proof, &http_agent(), "https://ecdlp.live")
}

fn submit_receipt_at(
    proof: &Proof,
    agent: &ureq::Agent,
    origin: &str,
) -> Result<serde_json::Value> {
    submit_receipt_at_checked(proof, agent, origin, false)
}

fn submit_receipt_at_checked(
    proof: &Proof,
    agent: &ureq::Agent,
    origin: &str,
    externally_confirmed_anchor: bool,
) -> Result<serde_json::Value> {
    let verified = VerifiedProof::new(proof.clone())?;
    post_verified_receipt_at_checked(&verified, agent, origin, externally_confirmed_anchor)
}

fn post_verified_receipt_at_checked(
    verified: &VerifiedProof,
    agent: &ureq::Agent,
    origin: &str,
    externally_confirmed_anchor: bool,
) -> Result<serde_json::Value> {
    let proof = verified.proof();
    if proof.beacon.round > daily_round(None)? && !externally_confirmed_anchor {
        return Err("cannot submit a future daily round".into());
    }
    let payload = serde_json::json!({"curve_id":proof.curve_id,"round":proof.beacon.round,
        "handle":proof.handle,"signature_hex":proof.signature_hex,"compute_ms":proof.compute_ms,
        "client_meta":format!("ecdlp-participant/{} ({} threads)", env!("CARGO_PKG_VERSION"),proof.threads)});
    // Never re-sign on retry: the same saved proof is safe to send again after an ambiguous network error.
    let response = agent
        .post(&format!("{origin}/api/submissions"))
        .send_json(payload);
    match response {
        Ok(resp) if (200..300).contains(&resp.status()) => {
            let receipt = serde_json::from_str(&read_response(resp)?)?;
            validate_submission_receipt(proof, &receipt)?;
            Ok(receipt)
        },
        Ok(resp) => Err(format!("unexpected HTTP {}: {}", resp.status(), read_response(resp)?).into()),
        Err(ureq::Error::Status(409, resp)) => {
            let message = read_response(resp)?;
            let existing_id = serde_json::from_str::<serde_json::Value>(&message)
                .ok()
                .and_then(|body| body["existingId"].as_u64());
            if let Some(id) = existing_id {
                if let Ok(Some(receipt)) = lookup_published_submission(proof, agent, origin, id) {
                    return Ok(receipt);
                }
            }
            if let Some(receipt) = lookup_saved_submission(proof, agent, origin)? { return Ok(receipt); }
            Err(format!("HTTP 409: {message}. No matching published proof bundle or daily leaderboard entry was found; proof remains saved.").into())
        },
        Err(ureq::Error::Status(code, resp)) => Err(format!("HTTP {code}: {}. Proof remains saved; 409 may mean this handle or nonce was already recorded.", read_response(resp)?).into()),
        Err(err) => Err(format!("Submission outcome unknown: {err}. Proof remains saved. Check the leaderboard before retrying this same file.").into()),
    }
}

fn validate_submission_receipt(proof: &Proof, receipt: &serde_json::Value) -> Result<()> {
    let submission = &receipt["submission"];
    if receipt["ok"] != true
        || submission["id"].as_u64().is_none_or(|id| id == 0)
        || submission["curveId"] != proof.curve_id
        || submission["round"] != proof.beacon.round
        || submission["handle"] != proof.handle
        || submission["signatureHex"] != proof.signature_hex
        || submission["publicKeyHex"] != proof.public_key_compressed
    {
        return Err("submission acknowledgement does not match the saved proof; outcome remains unconfirmed".into());
    }
    Ok(())
}

fn receipt_from_published_bundle(
    proof: &Proof,
    id: u64,
    bundle: &serde_json::Value,
) -> Option<serde_json::Value> {
    let published = &bundle["proof"];
    if id == 0
        || bundle["schema"] != "ecdlp.live/offline-verification-bundle/v1"
        || published["id"].as_u64() != Some(id)
        || published["curveId"] != proof.curve_id
        || published["handle"] != proof.handle
        || published["canonicalMessage"] != proof.message
        || published["signatureHex"] != proof.signature_hex
        || published["solveMs"].as_u64().is_none()
        || published["verifiedAtMs"].as_u64().is_none_or(|ms| ms == 0)
        || bundle["curve"]["id"] != proof.curve_id
        || bundle["curve"]["derivedPublicKey"]["compressedHex"] != proof.public_key_compressed
        || bundle["drand"]["round"] != proof.beacon.round
        || bundle["drand"]["randomnessHex"] != proof.beacon.randomness
        || bundle["drand"]["signatureHex"] != proof.beacon.signature
    {
        return None;
    }
    let receipt = serde_json::json!({
        "ok": true,
        "reconciled": true,
        "source": "published-proof-bundle",
        "submission": {
            "id": id,
            "curveId": proof.curve_id,
            "round": proof.beacon.round,
            "handle": proof.handle,
            "signatureHex": proof.signature_hex,
            "publicKeyHex": proof.public_key_compressed,
            "solveMs": published["solveMs"],
            "verifiedAtMs": published["verifiedAtMs"],
        }
    });
    validate_submission_receipt(proof, &receipt).ok()?;
    Some(receipt)
}

fn lookup_published_submission(
    proof: &Proof,
    agent: &ureq::Agent,
    origin: &str,
    id: u64,
) -> Result<Option<serde_json::Value>> {
    use std::io::Read;
    let response = agent
        .get(&format!("{origin}/api/proof/{id}/bundle"))
        .call()?;
    let mut data = Vec::new();
    response
        .into_reader()
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut data)?;
    if data.len() > 8 * 1024 * 1024 {
        return Err("published proof bundle exceeds retry lookup size limit".into());
    }
    let bundle: serde_json::Value = serde_json::from_slice(&data)?;
    Ok(receipt_from_published_bundle(proof, id, &bundle))
}

fn lookup_saved_submission(
    proof: &Proof,
    agent: &ureq::Agent,
    origin: &str,
) -> Result<Option<serde_json::Value>> {
    use std::io::Read;
    let date = date_for_daily_round(proof.beacon.round)?;
    let response = agent
        .get(&format!(
            "{origin}/api/leaderboard?scope=daily&curve={}&date={date}",
            proof.curve_id
        ))
        .call()?;
    let mut data = Vec::new();
    response
        .into_reader()
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut data)?;
    if data.len() > 8 * 1024 * 1024 {
        return Err("leaderboard exceeds retry lookup size limit".into());
    }
    let leaderboard: serde_json::Value = serde_json::from_slice(&data)?;
    for submission in leaderboard["entries"]
        .as_array()
        .ok_or("invalid leaderboard response")?
    {
        let receipt = serde_json::json!({"ok":true,"submission":submission,"reconciled":true});
        if validate_submission_receipt(proof, &receipt).is_ok() {
            return Ok(Some(receipt));
        }
    }
    Ok(None)
}

fn require_cuda() -> Result<()> {
    if cfg!(feature = "cuda") {
        Ok(())
    } else {
        Err("this binary has no CUDA backend; build with `cargo build --release --features cuda --locked`".into())
    }
}

struct CudaSettings {
    device: usize,
    gpu_threads: u32,
    legacy_kernel: bool,
    cubic_orbit: bool,
    negation_orbit: bool,
    walk_nonce: Option<u64>,
    dp_bits: Option<u32>,
    seed: u64,
    seconds: u64,
    max_points: u32,
    checkpoint: Option<PathBuf>,
}
fn solve_cuda(
    cid: CurveId,
    pk: &ecdlp_core::keygen::DerivedPublicKey,
    settings: CudaSettings,
) -> Result<(String, u64, u64)> {
    #[cfg(feature = "cuda")]
    {
        let r = general::Group::for_curve(cid);
        let target = r.target(pk)?;
        let path = settings.checkpoint.unwrap_or_else(|| {
            PathBuf::from(format!(
                "checkpoints/{}-{}-cuda{}.json",
                cid.as_str(),
                settings.seed,
                if settings.cubic_orbit {
                    "-cubic"
                } else if settings.negation_orbit {
                    "-negation"
                } else {
                    ""
                }
            ))
        });
        let stats = cuda::solve(
            cid,
            &target,
            cuda::Options {
                device: settings.device,
                gpu_threads: settings.gpu_threads,
                legacy_kernel: settings.legacy_kernel,
                cubic_orbit: settings.cubic_orbit,
                negation_orbit: settings.negation_orbit,
                walk_nonce: settings.walk_nonce,
                dp_bits: settings.dp_bits.unwrap_or_else(|| cuda::default_dp(cid)),
                seed: settings.seed,
                seconds: settings.seconds,
                max_points: settings.max_points as usize,
                checkpoint: if settings.walk_nonce.is_some() {
                    None
                } else {
                    Some(&path)
                },
            },
        )?;
        let d = stats.scalar.ok_or_else(|| {
            let recovery = if settings.walk_nonce.is_some() {
                "no checkpoint (fixed offline walk nonce)".to_string()
            } else {
                format!("checkpoint {}", path.display())
            };
            format!(
                "CUDA solver stopped: {}; {} ops, {} DPs; {recovery}",
                stats.reason, stats.ops, stats.dps
            )
        })?;
        if r.scale(&r.generator(), &d) != target {
            return Err("CUDA scalar failed CPU d*G == Q verification".into());
        }
        let width = cid.spec().sig_bytes;
        Ok((
            format!("{:0>width$}", d.to_str_radix(16)),
            stats.ops,
            stats.compute_ms,
        ))
    }
    #[cfg(not(feature = "cuda"))]
    {
        let CudaSettings {
            device,
            gpu_threads,
            legacy_kernel,
            cubic_orbit,
            negation_orbit,
            walk_nonce,
            dp_bits,
            seed,
            seconds,
            max_points,
            checkpoint,
        } = settings;
        let _ = (
            cid,
            pk,
            device,
            gpu_threads,
            legacy_kernel,
            cubic_orbit,
            negation_orbit,
            walk_nonce,
            dp_bits,
            seed,
            seconds,
            max_points,
            checkpoint,
        );
        require_cuda()?;
        unreachable!()
    }
}
fn cuda_check(device: usize) -> Result<()> {
    require_cuda()?;
    #[cfg(feature = "cuda")]
    {
        cuda::diagnose(device)
    }
    #[cfg(not(feature = "cuda"))]
    {
        let _ = device;
        unreachable!()
    }
}
fn cuda_devices() -> Result<()> {
    require_cuda()?;
    #[cfg(feature = "cuda")]
    {
        println!("{}", cuda::devices()?);
        Ok(())
    }
    #[cfg(not(feature = "cuda"))]
    {
        unreachable!()
    }
}
fn bench_cuda(
    curve: &str,
    seconds: u64,
    device: usize,
    gpu_threads: u32,
    negation_orbit: bool,
) -> Result<()> {
    require_cuda()?;
    #[cfg(feature = "cuda")]
    {
        let cid = CurveId::from_str(curve).ok_or("unknown curve")?;
        let group = general::Group::for_curve(cid);
        let secret = num_bigint::BigUint::from(0x123456789abcdefu64) % group.order();
        let target = group.scale(&group.generator(), &secret);
        let stats = cuda::solve(
            cid,
            &target,
            cuda::Options {
                device,
                gpu_threads,
                legacy_kernel: false,
                cubic_orbit: false,
                negation_orbit,
                walk_nonce: None,
                dp_bits: cuda::default_dp(cid),
                seed: 42,
                seconds,
                max_points: 1000000,
                checkpoint: None,
            },
        )?;
        if let Some(ref d) = stats.scalar {
            if d != &secret {
                return Err("CUDA known-answer recovery failed".into());
            }
        }
        let x2_variant = cuda::x2_selection(true)?;
        println!(
            "{}",
            serde_json::json!({"curve":curve,"backend":"cuda-mont96-v2","negation_orbit":negation_orbit,"device":device,"gpu_threads":gpu_threads,"walks":gpu_threads*8,"walks_per_cuda_thread":if x2_variant.is_some() { "2" } else { "1" },"x2_variant":x2_variant.unwrap_or("").trim_start_matches('_'),"ops":stats.ops,"compute_ms":stats.compute_ms,"setup_ms":stats.setup_ms,"search_ms":stats.search_ms,"search_ops":stats.search_ops,"ops_per_second":stats.search_ops as f64/(stats.search_ms as f64/1000.).max(1e-6),"end_to_end_ops_per_second":stats.ops as f64/(stats.compute_ms as f64/1000.).max(1e-6),"rate_scope":"search loop including transfers and DP processing; excludes setup and final checkpoint","dps":stats.dps,"recovered":stats.scalar.is_some(),"reason":stats.reason,"kernel_only":true})
        );
        Ok(())
    }
    #[cfg(not(feature = "cuda"))]
    {
        let _ = (curve, seconds, device, gpu_threads, negation_orbit);
        unreachable!()
    }
}

fn run() -> Result<()> {
    match Cli::parse().command {
        Command::Sieve { command } => sieve::run(command),
        Command::Daily { command } => daily::run(command),
        Command::RecordSprint(args) => sprint::run(args),
        Command::Cluster { command } => cluster::run(command),
        Command::BenchNative {
            curve,
            seconds,
            threads,
            orbit,
            mov,
        } => {
            let id = CurveId::from_str(&curve).ok_or("unknown curve")?;
            println!(
                "{}",
                native::benchmark(id, thread_count(threads), seconds, orbit, mov)?
            );
            Ok(())
        }
        Command::CudaCheck { device } => cuda_check(device),
        Command::CudaDevices => cuda_devices(),
        #[cfg(feature = "cuda")]
        Command::CudaMontDiff {
            device,
            cpu_only,
            pairs,
            seed,
        } => {
            println!(
                "{}",
                cuda::mont_diff_check((!cpu_only).then_some(device), pairs, seed)?
            );
            Ok(())
        }
        #[cfg(feature = "cuda")]
        Command::CudaBsgs(args) => cuda::bsgs::run(args),
        #[cfg(feature = "cuda")]
        Command::CudaPrecomputed(args) => cuda::precomp::run(args),
        #[cfg(feature = "cuda")]
        Command::CudaPrepareTable(args) => cuda::precomp::prepare(args),
        #[cfg(feature = "cuda")]
        Command::CudaRebase {
            source,
            out,
            dp_bits,
        } => {
            println!("{}", cuda::rebase_checkpoint(&source, &out, dp_bits)?);
            Ok(())
        }
        Command::BenchCuda {
            curve,
            seconds,
            device,
            gpu_threads,
            negation_orbit,
        } => bench_cuda(&curve, seconds, device, gpu_threads, negation_orbit),
        #[cfg(feature = "char3-qpa")]
        Command::Char3Preload {
            curve,
            field_logs,
            threads,
        } => {
            let params = char3::parameters(&curve).ok_or("QPA preload requires a char3 curve")?;
            let started = Instant::now();
            char3_qpa::preload(params, &field_logs, thread_count(threads))?;
            println!(
                "{}",
                serde_json::json!({"curve": curve, "field_logs": field_logs,
                    "generator_log_cached": true,
                    "preparation_seconds": started.elapsed().as_secs_f64()})
            );
            Ok(())
        }
        #[cfg(feature = "char3-qpa")]
        Command::Char3Prepare {
            curve,
            field_logs,
            threads,
        } => {
            let params =
                char3::parameters(&curve).ok_or("QPA preparation requires a char3 curve")?;
            let _lock = runtime::JobLock::acquire(&runtime::sidecar(&field_logs, ".lock"))?;
            let started = Instant::now();
            let bytes = char3_qpa::prepare(params, &field_logs, thread_count(threads))?;
            println!(
                "{}",
                serde_json::json!({"curve": curve, "field_logs": field_logs,
                    "table_bytes": bytes, "generator_log_cached": true,
                    "preparation_seconds": started.elapsed().as_secs_f64()})
            );
            Ok(())
        }
        Command::Curves => {
            let mut catalog = general::catalog();
            catalog
                .as_array_mut()
                .expect("catalog array")
                .push(serde_json::json!({
                    "curve": bn160::ID,
                    "bits": 160,
                    "backend": "generic-rho",
                    "estimated_rho_log2_ops": 80.0,
                    "project_estimate": "~2^80 ops",
                    "pairing_nfs": false,
                    "embedding_degree": 12,
                }));
            for params in [
                char3::parameters("char3-97"),
                char3::parameters("char3-163"),
            ]
            .into_iter()
            .flatten()
            {
                catalog
                    .as_array_mut()
                    .expect("catalog array")
                    .push(serde_json::json!({
                        "curve": params.id,
                        "bits": params.order().bits(),
                        "backend": "generic-char3-rho-v1",
                        "estimated_rho_log2_ops": params.order().bits() as f64 / 2.0,
                        "project_estimate": null,
                    "pairing_nfs": false,
                    "characteristic": 3,
                    "embedding_degree": 6
                    }));
            }
            for row in catalog.as_array_mut().expect("catalog array") {
                let supported = row["curve"]
                    .as_str()
                    .and_then(CurveId::from_str)
                    .is_some_and(walk96::supported);
                row["cuda_compiled"] = serde_json::json!(cfg!(feature = "cuda"));
                row["cuda_supported"] = serde_json::json!(supported);
                row["cuda_bsgs_supported"] = serde_json::json!(matches!(
                    row["curve"].as_str(),
                    Some("ecdlp-36" | "ss-36" | "ecdlp-52" | "ss-52")
                ));
                row["cuda_bsgs_compiled"] = serde_json::json!(cfg!(feature = "cuda"));
                let native_supported = row["curve"]
                    .as_str()
                    .and_then(CurveId::from_str)
                    .is_some_and(native::supported);
                row["native_supported"] = serde_json::json!(native_supported);
                row["crandall_supported"] = serde_json::json!(row["curve"]
                    .as_str()
                    .and_then(CurveId::from_str)
                    .is_some_and(native::crandall_supported));
                row["mov_supported"] = serde_json::json!(matches!(
                    row["curve"].as_str(),
                    Some(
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
                ));
                row["endomorphism_orbit_size"] = serde_json::json!(if matches!(
                    row["curve"].as_str(),
                    Some(
                        "secp144k1"
                            | "secp256k1"
                            | "bn-96"
                            | "bn-128"
                            | "bn254"
                            | "bls12-381"
                            | "bls12-184"
                            | "bls12-256"
                            | "bls24-509"
                    )
                ) {
                    6
                } else if native_supported {
                    2
                } else {
                    1
                });
                if native_supported && row["backend"] == "generic-rho" {
                    row["backend"] = serde_json::json!(if row["curve"] == "ss-68" {
                        "native-mov-fp2-v1"
                    } else {
                        "native-montgomery-rho-v1"
                    });
                }
            }
            println!("{}", serde_json::to_string_pretty(&catalog)?);
            Ok(())
        }
        Command::Solve(args) => solve(args),
        Command::Verify { proof } => {
            verify(&read_proof(&proof)?)?;
            println!("Valid: daily beacon, derived public key, handle-bound signature.");
            Ok(())
        }
        Command::Submit { proof } => submit(&read_proof(&proof)?),
        Command::Bench {
            curve,
            threads,
            trials,
            dp_bits,
            seed,
        } => bench(&curve, threads, trials, dp_bits, seed),
        Command::Bench80 { seconds, threads } => {
            let q = wide::point_mul(wide::G, 0x123456789abcdef01234);
            let threads = thread_count(threads);
            let start = Instant::now();
            let stats = wide::solve(
                q,
                wide::Options {
                    threads,
                    dp_bits: 22,
                    seed: 42,
                    seconds,
                    checkpoint: None,
                },
            )?;
            if let Some(d) = stats.scalar {
                if wide::point_mul(wide::G, d) != q {
                    return Err("80-bit benchmark failure".into());
                }
            }
            println!(
                "{}",
                serde_json::json!({"curve":"ecdlp-80","threads":threads,"seconds":start.elapsed().as_secs_f64(),"ops":stats.ops,"ops_per_second":stats.ops as f64/start.elapsed().as_secs_f64(),"dps":stats.dps,"kernel_only":true})
            );
            Ok(())
        }
        Command::BenchKernel {
            curve,
            seconds,
            threads,
        } => bench_kernel(&curve, seconds, thread_count(threads)),
    }
}

fn bench_kernel(curve: &str, seconds: u64, threads: usize) -> Result<()> {
    let cid = CurveId::from_str(curve).ok_or("unknown curve")?;
    let (ops, compute_ms, dps, backend) = match cid {
        CurveId::Ecdlp80 => {
            let q = wide::point_mul(wide::G, 0x123456789abcdef01234);
            let stats = wide::solve(
                q,
                wide::Options {
                    threads,
                    dp_bits: 22,
                    seed: 42,
                    seconds,
                    checkpoint: None,
                },
            )?;
            (stats.ops, stats.compute_ms, stats.dps, "crandall-80")
        }
        CurveId::Ecdlp96 => {
            let q = wide96::point_mul(wide96::G, 0x123456789abcdef01234);
            let stats = wide96::solve(
                q,
                wide96::Options {
                    threads,
                    dp_bits: 26,
                    seed: 42,
                    seconds,
                    checkpoint: None,
                },
            )?;
            (stats.ops, stats.compute_ms, stats.dps, "crandall-96")
        }
        _ => {
            let group = general::Group::for_curve(cid);
            let secret = num_bigint::BigUint::from(0x123456789abcdefu64) % group.order();
            let target = group.scale(&group.generator(), &secret);
            let stats = general::solve(
                cid,
                &target,
                general::Options {
                    threads,
                    dp_bits: 14,
                    seed: 42,
                    seconds,
                    max_points: 1000000,
                    checkpoint: None,
                },
            )?;
            if let Some(d) = stats.scalar {
                if d != secret {
                    return Err("known-answer kernel benchmark failed".into());
                }
            }
            (stats.ops, stats.compute_ms, stats.dps as u64, "generic-rho")
        }
    };
    println!(
        "{}",
        serde_json::json!({"curve":curve,"backend":backend,"threads":threads,"ops":ops,"compute_ms":compute_ms,"ops_per_second":ops as f64/(compute_ms as f64/1000.).max(1e-6),"dps":dps,"kernel_only":true})
    );
    Ok(())
}
fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests;
