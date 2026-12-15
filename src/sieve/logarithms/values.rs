//! Uniquely reconstructed virtual ideal logarithms, with all source witnesses.
pub(in crate::sieve) mod descent;
pub(in crate::sieve) mod extension;
use super::*;
use crate::sieve::{
    linear::{self, rank},
    Certificate as Solution, Mode,
};
use sha2::{Digest, Sha256};
use std::{
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

const SCHEMA: &str = "ecdlp-participant/sieve-field-logs/v1";
const METHOD: &str = "unique-phi8-frobenius-virtual-logs/v1";
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: String,
    method: String,
    curve: String,
    source_sha256: String,
    system_sha256: String,
    context_sha256: String,
    solution_sha256: String,
    rank_sha256: String,
    field_generator: [String; 2],
    values: Vec<String>,
    quartic_unit_log: String,
    quadratic_unit_log: String,
    quadratic_unit_image: [String; 2],
    factor_base_logs_certified: bool,
    complete_nfs: bool,
}
fn digest(value: &impl Serialize) -> Result<String> {
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(value)?)))
}
fn assemble(
    system: &System,
    context: &Context,
    solution: &Solution,
    rank: &rank::Certificate,
    control: &mut linear::Control,
) -> Result<Record> {
    let modulus = system.validate()?;
    if solution.mode != Mode::Solve {
        return Err("field logarithms require an affine solution".into());
    }
    let values = solution.verified_vector(system, &modulus)?;
    if context.system_sha256 != system.digest()?
        || context.columns.len() != values.len()
        || context.unit_maps.polynomial().curve() != system.curve
    {
        return Err("field-log context and system identity mismatch".into());
    }
    let rank_start = Instant::now();
    rank::verify_certificate(system, rank, control)?;
    if std::env::var_os("ECDLP_PROFILE_FIELD_LOG_REPLAY").is_some() {
        eprintln!(
            "Field-log replay rank certificate: {} ms",
            rank_start.elapsed().as_millis()
        );
    }
    control.check()?;
    let group =
        Supersingular::new(CurveId::from_str(&system.curve).ok_or("unknown field-log curve")?)?;
    let unit_column = context
        .columns
        .iter()
        .position(|c| *c == Column::QuadraticUnit {})
        .ok_or("missing quadratic unit column")?;
    let kappa = &values[unit_column];
    let unit = context.unit_maps.quadratic_field_image(Some(control))?;
    let generator = Fp2 {
        re: crate::sieve::number(&context.field_generator[0], &group.p)?,
        im: crate::sieve::number(&context.field_generator[1], &group.p)?,
    };
    let cofactor = (&group.p * &group.p - 1u32) / &modulus;
    if cofactor.modinv(&modulus).is_none()
        || generator.pow(&(&cofactor * kappa), &group.p) != unit.pow(&cofactor, &group.p)
    {
        return Err(
            "reconstructed quadratic unit logarithm fails its actual finite-field image".into(),
        );
    }
    control.check()?;
    Ok(Record {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        curve: system.curve.clone(),
        source_sha256: context.source_sha256.clone(),
        system_sha256: system.digest()?,
        context_sha256: digest(context)?,
        solution_sha256: digest(solution)?,
        rank_sha256: digest(rank)?,
        field_generator: context.field_generator.clone(),
        values: values.iter().map(|v| v.to_str_radix(16)).collect(),
        quartic_unit_log: BigUint::from(8u32)
            .modinv(&modulus)
            .ok_or("noninvertible quartic normalization")?
            .to_str_radix(16),
        quadratic_unit_log: kappa.to_str_radix(16),
        quadratic_unit_image: [unit.re.to_str_radix(16), unit.im.to_str_radix(16)],
        factor_base_logs_certified: true,
        complete_nfs: false,
    })
}
fn control(seconds: u64) -> Result<linear::Control> {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, std::sync::atomic::Ordering::Relaxed))?;
    Ok(linear::Control::new(
        Instant::now() + Duration::from_secs(seconds),
        stop,
    ))
}
fn status(record: &Record, columns: &[Column]) -> serde_json::Value {
    serde_json::json!({"curve":record.curve,"virtual_ideal_logs":columns.iter().filter(|c| c.prime().is_some()).count(),"factor_base_logs_certified":true,"complete_nfs":false})
}
/// Execution resources are absent from mathematical artifact identities.
#[derive(clap::Args, Clone)]
pub struct CpuArgs {
    /// Maximum workers for supported algebra and rank replay; lift search stays serial
    #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u16).range(1..=256))]
    threads: u16,
}
impl Default for CpuArgs {
    fn default() -> Self {
        Self { threads: 1 }
    }
}
impl CpuArgs {
    fn control(&self, seconds: u64) -> Result<linear::Control> {
        self.configure(control(seconds)?)
    }
    fn configure(&self, mut control: linear::Control) -> Result<linear::Control> {
        control.set_threads(self.threads.into())?;
        Ok(control)
    }
}
fn control_with_threads(seconds: u64, threads: usize) -> Result<linear::Control> {
    let mut control = control(seconds)?;
    control.set_threads(threads)?;
    Ok(control)
}
pub(in crate::sieve) fn certify(
    directory: &Path,
    solution: &Path,
    rank: &Path,
    out: &Path,
    seconds: u64,
    cpu: CpuArgs,
) -> Result<()> {
    if out.try_exists()? {
        return Err("field-log output directory already exists; refusing overwrite".into());
    }
    let mut control = cpu.control(seconds)?;
    let (source, system, context) = load_verified_controlled(directory, &control)?;
    let solution: Solution = crate::sieve::read(solution)?;
    let rank: rank::Certificate = crate::sieve::read(rank)?;
    let record = assemble(&system, &context, &solution, &rank, &mut control)?;
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out)?;
    source.save(&out.join("source.json"))?;
    save(&out.join("system.json"), &system)?;
    save(&out.join("log-context.json"), &context)?;
    save(&out.join("solution.json"), &solution)?;
    save(&out.join("rank.json"), &rank)?;
    // Publish last; a partial directory never verifies as a complete log bundle.
    save(&out.join("field-logs.json"), &record)?;
    println!("{}", status(&record, &context.columns));
    Ok(())
}
pub(in crate::sieve) fn verify_file(directory: &Path, seconds: u64, cpu: CpuArgs) -> Result<()> {
    let mut control = cpu.control(seconds)?;
    let verified = load(directory, &mut control)?;
    println!("{}", status(&verified.record, &verified.context.columns));
    Ok(())
}
struct Verified {
    context: Context,
    record: Record,
    exceptional_primes: Vec<u64>,
}
fn exceptional_primes(sources: &[Snapshot]) -> Vec<u64> {
    // Fixed anti-invariant factors need division even though their zero logs
    // have no matrix column. Include two even for a base smaller than two.
    let mut primes = BTreeSet::from([2]);
    for source in sources {
        primes.extend(
            source
                .manifest
                .base()
                .exceptional_primes(1)
                .into_iter()
                .map(u64::from),
        );
    }
    primes.into_iter().collect()
}
fn load(directory: &Path, control: &mut linear::Control) -> Result<Verified> {
    let started = Instant::now();
    let (sources, system, context) = load_verified_controlled(directory, control)?;
    if std::env::var_os("ECDLP_PROFILE_FIELD_LOG_REPLAY").is_some() {
        eprintln!(
            "Field-log replay source and equations total: {} ms",
            started.elapsed().as_millis()
        );
    }
    let exceptional_primes = exceptional_primes(sources.sources());
    // Keep the same memory lifetime as the old loader: rank replay needs the
    // exported system, not the much larger relation snapshots behind it.
    drop(sources);
    let solution: Solution = crate::sieve::read(&directory.join("solution.json"))?;
    let rank: rank::Certificate = crate::sieve::read(&directory.join("rank.json"))?;
    let record: Record = crate::sieve::read(&directory.join("field-logs.json"))?;
    let expected = assemble(&system, &context, &solution, &rank, control)?;
    if serde_json::to_value(&record)? != serde_json::to_value(&expected)? {
        return Err("field-log values, witnesses, bindings or normalization mismatch".into());
    }
    if std::env::var_os("ECDLP_PROFILE_FIELD_LOG_REPLAY").is_some() {
        eprintln!(
            "Field-log replay total: {} ms",
            started.elapsed().as_millis()
        );
    }
    Ok(Verified {
        exceptional_primes,
        context,
        record,
    })
}

pub(in crate::sieve) struct OrdinaryCoverage {
    polynomial_sha256: String,
    columns: BTreeSet<Column>,
}
impl OrdinaryCoverage {
    pub(in crate::sieve) fn polynomial_sha256(&self) -> &str {
        &self.polynomial_sha256
    }
    pub(in crate::sieve) fn contains(&self, side: usize, prime: u64, root: u64) -> Result<bool> {
        let (column, _) = orbit(side, prime, root)?;
        Ok(self.columns.contains(&column))
    }
}
pub(in crate::sieve) fn ordinary_coverage(
    directory: &Path,
    extension_path: Option<&Path>,
    deadline: Instant,
    stop: Arc<AtomicBool>,
    threads: usize,
) -> Result<OrdinaryCoverage> {
    let mut control = linear::Control::new(deadline, stop);
    control.set_threads(threads)?;
    let verified = load(directory, &mut control)?;
    let additions = extension_path
        .map(|path| extension::additions(&verified, path, &control))
        .transpose()?;
    let polynomial_sha256 = verified.context.unit_maps.polynomial().digest()?;
    let mut columns: BTreeSet<Column> = verified
        .context
        .columns
        .into_iter()
        .filter(|column| matches!(column, Column::Ideal { .. }))
        .collect();
    if let Some(additions) = additions {
        columns.extend(
            additions
                .into_keys()
                .filter(|column| matches!(column, Column::Ideal { .. })),
        );
    }
    control.check()?;
    Ok(OrdinaryCoverage {
        polynomial_sha256,
        columns,
    })
}

#[cfg(test)]
mod tests;
