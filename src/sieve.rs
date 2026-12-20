//! Native sieve components and bounded smooth-lift searches; no complete NFS yet.
mod cofactor;
mod factor_base;
mod linear;
mod logarithms;
mod polynomial;
mod relations;
mod schirokauer;
mod units;
use crate::{general::Group, Result};
use clap::{Subcommand, ValueEnum};
use ecdlp_core::curves::CurveId;
use num_bigint::BigUint;
use num_traits::Zero;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

const SYSTEM: &str = "ecdlp-participant/sieve-linear-system/v1";
const MODULAR_SYSTEM: &str = "ecdlp-participant/sieve-linear-system/v2";
const CERTIFICATE: &str = "ecdlp-participant/sieve-linear-certificate/v1";
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_LOG_BYTES: u64 = 256 * 1024 * 1024;
const MAX_RELATION_ROWS: usize = 200_000;
const MAX_RELATION_TERMS: usize = 4_000_000;
const MAX_LOG_COLUMNS: usize = 200_000;
pub(crate) const MAX_FIELD_TRIALS: u64 = 10_000_000;

pub(crate) struct FieldSearch<'a> {
    pub logs: &'a Path,
    pub extension: Option<&'a Path>,
    pub descent_directory: Option<&'a Path>,
    pub trials: u64,
    pub seed: u64,
    pub seconds: u64,
    pub threads: usize,
}
pub(crate) fn solve_curve(
    id: CurveId,
    target: &crate::general::Point,
    search: FieldSearch<'_>,
) -> Result<BigUint> {
    logarithms::values::descent::curve::solve(id, target, search)
}
pub(crate) use logarithms::values::descent::curve::PreparedCurve;
pub(crate) fn prepare_curve(id: CurveId, search: FieldSearch<'_>) -> Result<PreparedCurve> {
    logarithms::values::descent::curve::prepare(id, search)
}

#[derive(Subcommand)]
pub enum Command {
    /// Certify a native MNT4-126 curve-to-Fp4 Tate reduction; no TNFS search
    Mnt4Pairing(crate::pairing::mnt4::Args),
    /// Compare checked Tate/ate pairings on matched inputs, alternating order
    BenchmarkMnt4(crate::pairing::mnt4::BenchmarkArgs),
    /// Replay the tower, G2 eigenspace and both MNT4 pairing images
    VerifyMnt4Pairing { certificate: PathBuf },
    /// Certify the logarithm of an already chosen linear algebraic lift
    FieldLift(logarithms::values::descent::LiftArgs),
    /// Extend certified ideal logarithms by replayable relation-graph descent
    ExtendFieldLogs(logarithms::values::extension::Args),
    /// Keep implication and full-rank pivot witnesses needed by a field-log extension
    CompactLogExtension(logarithms::values::extension::CompactArgs),
    /// Replay descent implications against a fully certified base precomputation
    VerifyLogExtension {
        #[arg(long)]
        logs: PathBuf,
        #[arg(long)]
        certificate: PathBuf,
        #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        #[command(flatten)]
        cpu: logarithms::values::CpuArgs,
    },
    /// Certify a quadratic unit class from verified complete relation divisors
    UnitClass(units::relation::Args),
    /// Check all relation divisors, unit-map rank and field-image arithmetic
    VerifyUnitClass { certificate: PathBuf },
    /// Recover an SS curve scalar via pairings and certified smooth-lift searches
    CurveTarget(logarithms::values::descent::curve::Args),
    /// Check both pairing logarithms and the original curve scalar
    VerifyCurveTarget { certificate: PathBuf },
    /// Recover an ell-primary target log through a bounded smooth-lift search
    FieldTarget(logarithms::values::descent::Args),
    /// Find and certify a bounded recursive ordinary-ideal descent using durable journals
    DescendIdeal(logarithms::values::extension::recursive::Args),
    /// Prepare a shared, bounded recursive workspace for field and curve targets
    PrepareDescent(logarithms::values::extension::recursive::forest::PrepareArgs),
    /// Verify an individual field result by exact exponentiation, without search
    VerifyFieldTarget { certificate: PathBuf },
    /// Reconstruct certified virtual ideal logs from equations, rank and residual
    CertifyFieldLogs {
        #[arg(long)]
        directory: PathBuf,
        #[arg(long)]
        solution: PathBuf,
        #[arg(long)]
        rank: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        #[command(flatten)]
        cpu: logarithms::values::CpuArgs,
    },
    /// Rebuild field-log witnesses, rank proof, normalization and every residual
    VerifyFieldLogs {
        directory: PathBuf,
        #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        #[command(flatten)]
        cpu: logarithms::values::CpuArgs,
    },
    /// Prove full column rank by exact elimination and nondegenerate CG replay
    Rank {
        #[arg(long)]
        system: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Replay bounded degree-one/two/three filtering before the rank witness
        #[arg(long)]
        filter: bool,
        #[arg(long,default_value_t=8,value_parser=clap::value_parser!(u32).range(1..=64))]
        attempts: u32,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        /// Reuse a private CPU pool for sufficiently large sparse products
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u16).range(1..=256))]
        threads: u16,
    },
    /// Replay every rank-witness operation; residual-only proofs are insufficient
    VerifyRank {
        #[arg(long)]
        system: PathBuf,
        #[arg(long)]
        certificate: PathBuf,
        #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u16).range(1..=256))]
        threads: u16,
    },
    /// Build self-contained, Frobenius-reduced NFS logarithm equations
    BuildLogSystem {
        #[arg(long, required_unless_present_any = ["snapshots", "batch"], num_args=1..)]
        relations: Vec<PathBuf>,
        /// Portable, mathematically verified relation snapshots
        #[arg(long, required_unless_present_any = ["relations", "batch"], num_args=1..)]
        snapshots: Vec<PathBuf>,
        /// Stopped special-q batch; include its nonempty verified child journals
        #[arg(long)]
        batch: Option<PathBuf>,
        /// Pool identical factor bases; supports up to 4096 sources within shared row/byte limits
        #[arg(long)]
        compact_sources: bool,
        /// Rewitness checked rows on shared physical grids; changes source identities
        #[arg(long, requires = "compact_sources")]
        coalesce_sources: bool,
        /// Retain the normalized large-prime core; protect the largest input factor-base bound
        #[arg(long)]
        prune_singletons: bool,
        /// Protect ideals up to this prime; default is the largest input factor-base bound
        #[arg(long,requires="prune_singletons",value_parser=clap::value_parser!(u32).range(2..=1000000))]
        core_bound: Option<u32>,
        #[arg(long)]
        unit_maps: PathBuf,
        #[arg(long)]
        directory: PathBuf,
    },
    /// Verify and filter large campaigns using a bounded disk-backed relation graph
    FilterRelations(logarithms::stream::Args),
    /// Rebuild every logarithm equation from its saved mathematical witnesses
    VerifyLogSystem { directory: PathBuf },
    /// Certify rank-one unit-map projections using a compact Pell-unit witness
    UnitMaps {
        #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
        polynomial: Option<PathBuf>,
        #[arg(long)]
        resume: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        /// Additional continued-fraction terms (100 million total maximum)
        #[arg(long,default_value_t=1000000,value_parser=clap::value_parser!(u64).range(0..=100000000))]
        work: u64,
        #[arg(long,default_value_t=60,value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
    },
    /// Replay a saved unit-map certificate or incomplete continued-fraction prefix
    VerifyUnitMaps { certificate: PathBuf },
    /// Apply certified, normalized unit-map projections to an algebraic element
    ProjectMaps {
        #[arg(long)]
        unit_maps: PathBuf,
        #[arg(
            long,
            value_delimiter = ',',
            allow_hyphen_values = true,
            required = true
        )]
        coefficients: Vec<String>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Recompute normalized projected maps and the embedded unit witness
    VerifyProjectedMaps { certificate: PathBuf },
    /// Collect resumable special-q jobs with bounded native CPU workers
    CollectBatch(relations::batch::Args),
    /// Inspect special-q batch progress; stopped batches replay every journal
    BatchStatus { directory: PathBuf },
    /// Sieve primitive linear elements into a resumable verified relation journal
    CollectRelations {
        #[arg(long)]
        directory: PathBuf,
        /// Required only when creating a new collection
        #[arg(long)]
        factor_base: Option<PathBuf>,
        /// New collection: factor only quadratic norms for unit-class witnesses
        #[arg(long)]
        quadratic_only: bool,
        /// New collection: sample a rational strip near a real quadratic-norm root
        #[arg(long)]
        quadratic_root: bool,
        /// New collection: include proved maximal-order quadratic exceptional factors
        #[arg(long)]
        quadratic_exceptions: bool,
        /// Sieve this side first; factor sparse survivors on the other side with an exact prime-product tree
        #[arg(long, conflicts_with = "quadratic_only")]
        sieve_first: Option<relations::FirstSide>,
        /// New collection: ordinary special-q prime, within the factor base or large-prime plan
        #[arg(long, requires_all=["special_q_side", "special_q_root"], conflicts_with="quadratic_only", value_parser=clap::value_parser!(u64).range(2..=1000000000000))]
        special_q: Option<u64>,
        /// New collection: polynomial side of the special-q ideal
        #[arg(long, requires = "special_q")]
        special_q_side: Option<relations::FirstSide>,
        /// New collection: ordinary root of the special-q ideal
        #[arg(long, requires="special_q", value_parser=clap::value_parser!(u64).range(0..1000000000000))]
        special_q_root: Option<u64>,
        /// New collection: inclusive offset range [-radius, radius]
        #[arg(long, value_parser=clap::value_parser!(u32).range(1..=1000000))]
        radius: Option<u32>,
        /// New collection: first grid row, inclusive (default 1)
        #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1000000))]
        b_min: Option<u32>,
        /// New collection: inclusive b range [1, b_max]
        #[arg(long, value_parser=clap::value_parser!(u32).range(1..=1000000))]
        b_max: Option<u32>,
        /// New collection: maximum large prime factors per side, with multiplicity (default 2)
        #[arg(long, value_parser=clap::value_parser!(u32).range(0..=3))]
        large_primes: Option<u32>,
        /// New collection: each large prime is at most this value (default min(bound^2, 10^12, ell-1))
        #[arg(long, value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
        large_prime_bound: Option<u64>,
        /// New collection: native arithmetic work per candidate side (default 100000)
        #[arg(long, value_parser=clap::value_parser!(u64).range(1..=1000000000))]
        cofactor_work: Option<u64>,
        #[arg(long, default_value_t=60, value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        /// Maximum additional accepted rows in this invocation
        #[arg(long, default_value_t=10000, value_parser=clap::value_parser!(u64).range(1..=1000000))]
        rows: u64,
        /// Total journal disk budget; may be raised on resume
        #[arg(long, default_value_t=1073741824, value_parser=clap::value_parser!(u64).range(4096..=1099511627776))]
        max_bytes: u64,
    },
    /// Stream and mathematically verify every saved relation without altering it
    VerifyRelations { directory: PathBuf },
    /// Factor a positive 256-bit integer, retaining only proved primes
    Cofactor {
        #[arg(long, required_unless_present = "resume", conflicts_with = "resume")]
        number: Option<String>,
        #[arg(long)]
        resume: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t=1000000, value_parser=clap::value_parser!(u64).range(0..=1000000000))]
        work: u64,
        #[arg(long, default_value_t=60, value_parser=clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        #[arg(long, default_value_t=1000, value_parser=clap::value_parser!(u32).range(2..=1000000))]
        trial_bound: u32,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, value_enum, default_value = "auto")]
        method: cofactor::Method,
        #[arg(long,default_value_t=2000,value_parser=clap::value_parser!(u32).range(2..=1000000))]
        ecm_b1: u32,
        #[arg(long,default_value_t=20000,value_parser=clap::value_parser!(u32).range(2..=1000000))]
        ecm_b2: u32,
        #[arg(long,default_value_t=64,value_parser=clap::value_parser!(u32).range(1..=4096))]
        ecm_curves: u32,
    },
    /// Independently check prime proofs and the exact factor/remainder product
    VerifyCofactor { certificate: PathBuf },
    /// Compute exact full Schirokauer vectors for an NFS algebraic element
    Schirokauer {
        #[arg(long)]
        polynomial: PathBuf,
        /// Ascending signed decimal coefficients; use --coefficients=1,-2
        #[arg(
            long,
            value_delimiter = ',',
            allow_hyphen_values = true,
            required = true
        )]
        coefficients: Vec<String>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Recompute a saved Schirokauer vector certificate
    VerifySchirokauer { certificate: PathBuf },
    /// Build ordinary simple degree-one prime ideals for certified SS polynomials
    BuildFactorBase {
        #[arg(long)]
        polynomial: PathBuf,
        #[arg(long, default_value_t = 10000, value_parser = clap::value_parser!(u32).range(2..=1000000))]
        bound: u32,
        #[arg(long)]
        out: PathBuf,
    },
    /// Verify every prime, ordinary root and exceptional-prime classification
    VerifyFactorBase { factor_base: PathBuf },
    /// Select and certify native conjugation polynomials for an SS Fp2 target
    SelectFp2 {
        #[arg(long, default_value = "ss-128", value_parser = crate::parse_curve)]
        curve: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Rank bounded native conjugation candidates by sampled size and root properties
    SearchFp2(polynomial::SearchArgs),
    /// Check polynomial irreducibility, resultant, lattice and field isomorphism
    VerifyFp2 { certificate: PathBuf },
    /// Solve a sparse modular system or find a verified nonzero kernel vector
    Linear {
        #[arg(long)]
        system: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_enum)]
        mode: Mode,
        #[arg(long, default_value_t = 600, value_parser = clap::value_parser!(u64).range(1..=86400))]
        seconds: u64,
        #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u32).range(1..=64))]
        attempts: u32,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        /// Remove bounded degree-one/two/three columns and reconstruct the original vector
        #[arg(long)]
        filter: bool,
        /// Affine solve: share sparse passes across 2–16 Krylov vectors; one keeps the scalar route
        #[arg(long, default_value_t=1,value_parser=clap::value_parser!(u32).range(1..=16))]
        block_size: u32,
        /// Reuse a private CPU pool for sufficiently large sparse products
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u16).range(1..=256))]
        threads: u16,
    },
    /// Independently verify every original equation in a saved linear certificate
    VerifyLinear {
        #[arg(long)]
        system: PathBuf,
        #[arg(long)]
        certificate: PathBuf,
    },
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Solve,
    Kernel,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum Coefficient {
    Signed(i64),
    Residue(String),
}
impl Coefficient {
    fn residue(&self, modulus: &BigUint) -> Result<BigUint> {
        match self {
            Self::Signed(n) => {
                let value = BigUint::from(n.unsigned_abs()) % modulus;
                Ok(if *n < 0 && !value.is_zero() {
                    modulus - value
                } else {
                    value
                })
            }
            Self::Residue(s) => number(s, modulus),
        }
    }
    #[cfg(test)]
    fn signed(&self) -> i64 {
        match self {
            Self::Signed(n) => *n,
            Self::Residue(_) => panic!("integer reference requires signed coefficients"),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct System {
    schema: String,
    curve: String,
    columns: usize,
    // Repeated columns and negative exponents are accepted and combined modulo n.
    rows: Vec<Vec<(usize, Coefficient)>>,
    // Canonical lowercase hex, without 0x. Required for solve, absent for kernel.
    rhs: Option<Vec<String>>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Certificate {
    schema: String,
    system_sha256: String,
    curve: String,
    mode: Mode,
    vector: Vec<String>,
    attempts: u32,
    matrix_applications: u64,
    elapsed_ms: u64,
}
impl Certificate {
    fn verified_vector(&self, system: &System, modulus: &BigUint) -> Result<Vec<BigUint>> {
        if self.schema != CERTIFICATE
            || self.system_sha256 != system.digest()?
            || self.curve != system.curve
            || self.vector.len() != system.columns
        {
            return Err("linear certificate schema, identity or dimensions mismatch".into());
        }
        let vector = self
            .vector
            .iter()
            .map(|s| number(s, modulus))
            .collect::<Result<Vec<_>>>()?;
        system.verify(modulus, self.mode, &vector)?;
        Ok(vector)
    }
}

fn read_bounded<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> Result<T> {
    let mut raw = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > limit {
        return Err(format!("sieve input exceeds {} MiB", limit / (1024 * 1024)).into());
    }
    Ok(serde_json::from_slice(&raw)?)
}
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    read_bounded(path, MAX_BYTES)
}
fn read_log<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    read_bounded(path, MAX_LOG_BYTES)
}
fn number(s: &str, modulus: &BigUint) -> Result<BigUint> {
    if s.is_empty()
        || s.len() > modulus.bits().div_ceil(4) as usize
        || (s.len() > 1 && s.starts_with('0'))
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("expected a canonical reduced lowercase hexadecimal value".into());
    }
    let value = BigUint::parse_bytes(s.as_bytes(), 16).ok_or("invalid hex value")?;
    if &value >= modulus {
        return Err("linear value is not reduced modulo the subgroup order".into());
    }
    Ok(value)
}
impl System {
    fn validate(&self) -> Result<BigUint> {
        if !matches!(self.schema.as_str(), SYSTEM | MODULAR_SYSTEM)
            || self.columns == 0
            || self.columns > MAX_LOG_COLUMNS
            || self.rows.is_empty()
            || self.rows.len() > MAX_RELATION_ROWS
            || self.rows.iter().map(Vec::len).sum::<usize>() > MAX_RELATION_TERMS
            || self
                .rows
                .iter()
                .flatten()
                .any(|(column, _)| *column >= self.columns)
        {
            return Err(
                "invalid sieve matrix schema, dimensions, entry count or column index".into(),
            );
        }
        let modulus = if let Some(parameters) = crate::char3::parameters(&self.curve) {
            BigUint::parse_bytes(parameters.order_hex.as_bytes(), 16)
                .ok_or("invalid characteristic-three subgroup modulus")?
        } else {
            let id = CurveId::from_str(&self.curve).ok_or("unknown curve for subgroup modulus")?;
            Group::for_curve(id).order()
        };
        for (_, coefficient) in self.rows.iter().flatten() {
            if let Coefficient::Residue(s) = coefficient {
                if self.schema != MODULAR_SYSTEM {
                    return Err("hexadecimal coefficients require linear-system/v2".into());
                }
                number(s, &modulus)?;
            }
        }
        if let Some(rhs) = &self.rhs {
            if rhs.len() != self.rows.len() {
                return Err("right-hand side dimension mismatch".into());
            }
            for s in rhs {
                number(s, &modulus)?;
            }
        }
        Ok(modulus)
    }
    fn digest(&self) -> Result<String> {
        Ok(hex::encode(Sha256::digest(serde_json::to_vec(self)?)))
    }
    /// Deliberately independent BigUint path, using the original uncombined rows.
    fn verify(&self, modulus: &BigUint, mode: Mode, vector: &[BigUint]) -> Result<()> {
        if vector.len() != self.columns || vector.iter().any(|x| x >= modulus) {
            return Err("linear certificate vector dimension or range mismatch".into());
        }
        if mode == Mode::Kernel && vector.iter().all(Zero::is_zero) {
            return Err("a zero vector is not a kernel certificate".into());
        }
        if mode == Mode::Solve && self.rhs.is_none() {
            return Err("solve requires a right-hand side".into());
        }
        if mode == Mode::Kernel && self.rhs.is_some() {
            return Err("kernel mode requires an absent/null right-hand side".into());
        }
        for (row, entries) in self.rows.iter().enumerate() {
            let mut sum = BigUint::zero();
            for (column, coefficient) in entries {
                match coefficient {
                    Coefficient::Signed(n) => {
                        let term = &vector[*column] * n.unsigned_abs() % modulus;
                        sum = if *n < 0 {
                            (sum + modulus - term) % modulus
                        } else {
                            (sum + term) % modulus
                        };
                    }
                    Coefficient::Residue(s) => {
                        sum = (sum + &vector[*column] * number(s, modulus)?) % modulus;
                    }
                }
            }
            let expected = match mode {
                Mode::Kernel => BigUint::zero(),
                Mode::Solve => number(&self.rhs.as_ref().unwrap()[row], modulus)?,
            };
            if sum != expected {
                return Err(format!("linear residual failed at original row {row}").into());
            }
        }
        Ok(())
    }
}
pub fn run(command: Command) -> Result<()> {
    // Dispatch shares the same immutable output and bounded certificate rules.
    match command {
        Command::Mnt4Pairing(args) => crate::pairing::mnt4::create(args)?,
        Command::BenchmarkMnt4(args) => crate::pairing::mnt4::benchmark(args)?,
        Command::VerifyMnt4Pairing { certificate } => {
            crate::pairing::mnt4::verify_file(&certificate)?
        }
        Command::FieldLift(args) => logarithms::values::descent::run_lift(args)?,
        Command::ExtendFieldLogs(args) => logarithms::values::extension::run(args)?,
        Command::CompactLogExtension(args) => logarithms::values::extension::compact(args)?,
        Command::VerifyLogExtension {
            logs,
            certificate,
            seconds,
            cpu,
        } => logarithms::values::extension::verify_file(&logs, &certificate, seconds, cpu)?,
        Command::UnitClass(args) => units::relation::run(args)?,
        Command::VerifyUnitClass { certificate } => units::relation::verify_file(&certificate)?,
        Command::CurveTarget(args) => logarithms::values::descent::curve::run(args)?,
        Command::VerifyCurveTarget { certificate } => {
            logarithms::values::descent::curve::verify_file(&certificate)?
        }
        Command::FieldTarget(args) => logarithms::values::descent::run(args)?,
        Command::DescendIdeal(args) => logarithms::values::extension::recursive::run(args)?,
        Command::PrepareDescent(args) => {
            logarithms::values::extension::recursive::forest::prepare(args)?
        }
        Command::VerifyFieldTarget { certificate } => {
            logarithms::values::descent::verify_file(&certificate)?
        }
        Command::CertifyFieldLogs {
            directory,
            solution,
            rank,
            out,
            seconds,
            cpu,
        } => logarithms::values::certify(&directory, &solution, &rank, &out, seconds, cpu)?,
        Command::VerifyFieldLogs {
            directory,
            seconds,
            cpu,
        } => logarithms::values::verify_file(&directory, seconds, cpu)?,
        Command::Rank {
            system,
            out,
            filter,
            attempts,
            seed,
            seconds,
            threads,
        } => linear::rank::create_file(
            &system,
            &out,
            filter,
            attempts,
            seed,
            seconds,
            threads.into(),
        )?,
        Command::VerifyRank {
            system,
            certificate,
            seconds,
            threads,
        } => linear::rank::verify_file(&system, &certificate, seconds, threads.into())?,
        Command::BuildLogSystem {
            mut relations,
            snapshots,
            batch,
            compact_sources,
            coalesce_sources,
            prune_singletons,
            core_bound,
            unit_maps,
            directory,
        } => {
            if let Some(batch) = batch {
                relations.extend(relations::batch::sources(&batch)?);
            }
            logarithms::build(
                &relations,
                &snapshots,
                &unit_maps,
                &directory,
                logarithms::SourceOptions {
                    compact: compact_sources,
                    coalesce: coalesce_sources,
                },
                prune_singletons,
                core_bound,
            )?;
        }
        Command::FilterRelations(args) => logarithms::stream::run(args)?,
        Command::VerifyLogSystem { directory } => logarithms::verify_file(&directory)?,
        Command::UnitMaps {
            polynomial,
            resume,
            out,
            work,
            seconds,
        } => units::run(units::Args {
            polynomial,
            resume,
            out,
            work,
            seconds,
        })?,
        Command::VerifyUnitMaps { certificate } => units::verify_file(&certificate)?,
        Command::ProjectMaps {
            unit_maps,
            coefficients,
            out,
        } => units::project_file(&unit_maps, coefficients, &out)?,
        Command::VerifyProjectedMaps { certificate } => units::verify_projected_file(&certificate)?,
        Command::CollectBatch(args) => relations::batch::run(args)?,
        Command::BatchStatus { directory } => relations::batch::status_file(&directory)?,
        Command::CollectRelations {
            directory,
            factor_base,
            quadratic_only,
            quadratic_root,
            quadratic_exceptions,
            sieve_first,
            special_q,
            special_q_side,
            special_q_root,
            radius,
            b_min,
            b_max,
            large_primes,
            large_prime_bound,
            cofactor_work,
            seconds,
            rows,
            max_bytes,
        } => relations::collect(relations::Args {
            directory,
            factor_base,
            quadratic_only,
            quadratic_root,
            quadratic_exceptions,
            sieve_first,
            special_q,
            special_q_side,
            special_q_root,
            radius,
            b_min,
            b_max,
            large_primes,
            large_prime_bound,
            cofactor_work,
            seconds,
            rows,
            max_bytes,
        })?,
        Command::VerifyRelations { directory } => relations::verify_file(&directory)?,
        Command::Cofactor {
            number,
            resume,
            out,
            work,
            seconds,
            trial_bound,
            seed,
            method,
            ecm_b1,
            ecm_b2,
            ecm_curves,
        } => cofactor::run(cofactor::Args {
            number,
            resume,
            out,
            work,
            seconds,
            trial_bound,
            seed,
            method,
            ecm_b1,
            ecm_b2,
            ecm_curves,
        })?,
        Command::VerifyCofactor { certificate } => cofactor::verify_file(&certificate)?,
        Command::Schirokauer {
            polynomial,
            coefficients,
            out,
        } => schirokauer::compute(&polynomial, coefficients, &out)?,
        Command::VerifySchirokauer { certificate } => schirokauer::verify_file(&certificate)?,
        Command::BuildFactorBase {
            polynomial,
            bound,
            out,
        } => factor_base::build(&polynomial, bound, &out)?,
        Command::VerifyFactorBase { factor_base } => factor_base::verify_file(&factor_base)?,
        Command::SelectFp2 { curve, out } => polynomial::select(&curve, &out)?,
        Command::SearchFp2(args) => polynomial::search(args)?,
        Command::VerifyFp2 { certificate } => polynomial::verify_file(&certificate)?,
        Command::Linear {
            system,
            out,
            mode,
            seconds,
            attempts,
            seed,
            filter,
            block_size,
            threads,
        } => {
            if out.try_exists()? {
                return Err("certificate already exists; refusing overwrite".into());
            }
            let system: System = read_log(&system)?;
            let modulus = system.validate()?;
            if mode == Mode::Solve && system.rhs.is_none() {
                return Err("solve requires a right-hand side".into());
            }
            if mode == Mode::Kernel && system.rhs.is_some() {
                return Err("kernel mode requires an absent/null right-hand side".into());
            }
            if mode != Mode::Solve && block_size != 1 {
                return Err("block Krylov currently requires affine solve mode".into());
            }
            let stop = Arc::new(AtomicBool::new(false));
            let signal = stop.clone();
            ctrlc::set_handler(move || signal.store(true, std::sync::atomic::Ordering::Relaxed))?;
            let start = Instant::now();
            let mut control = linear::Control::new(start + Duration::from_secs(seconds), stop);
            control.set_block_size(block_size as usize)?;
            control.set_threads(threads.into())?;
            macro_rules! solve_width {
                ($limbs:literal) => {{
                    let solver = if filter {
                        linear::run_filtered::<$limbs>
                    } else {
                        linear::run::<$limbs>
                    };
                    solver(&system, &modulus, mode, attempts, seed, &mut control)
                }};
            }
            let answer = match modulus
                .bits()
                .div_ceil(u64::from(crypto_bigint::Word::BITS))
            {
                1 => solve_width!(1)?,
                2 => solve_width!(2)?,
                3 => solve_width!(3)?,
                4 => solve_width!(4)?,
                5 => solve_width!(5)?,
                6 => solve_width!(6)?,
                7 => solve_width!(7)?,
                8 => solve_width!(8)?,
                9 => solve_width!(9)?,
                _ => {
                    return Err(
                        "unsupported subgroup width for native sparse linear algebra".into(),
                    )
                }
            };
            system.verify(&modulus, mode, &answer.vector)?;
            let certificate = Certificate {
                schema: CERTIFICATE.into(),
                system_sha256: system.digest()?,
                curve: system.curve.clone(),
                mode,
                vector: answer.vector.iter().map(|x| x.to_str_radix(16)).collect(),
                attempts: answer.attempts,
                matrix_applications: control.applications,
                elapsed_ms: start.elapsed().as_millis().try_into()?,
            };
            crate::save_new(&out, &certificate)?;
            println!(
                "Verified every original equation; saved native linear certificate to {}",
                out.display()
            );
            println!("This is a sieve component certificate, not an ecdlp.live proof.");
        }
        Command::VerifyLinear {
            system,
            certificate,
        } => {
            let system: System = read_log(&system)?;
            let modulus = system.validate()?;
            let certificate: Certificate = read(&certificate)?;
            certificate.verified_vector(&system, &modulus)?;
            println!(
                "Valid native linear certificate: all original equations verified independently."
            );
        }
    }
    Ok(())
}
