//! Parallel native special-q jobs. Child journals, not a summary cache, certify work.
use super::*;
use std::sync::{atomic::AtomicUsize, Mutex};
pub(super) mod generate;
mod orbits;

const SCHEMA: &str = "ecdlp-participant/sieve-batch/v1";
const STATUS: &str = "ecdlp-participant/sieve-batch-status/v1";
const MAX_JOBS: usize = 4096;

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    directory: PathBuf,
    /// Creation only; saved in the batch for portable resume
    #[arg(long)]
    factor_base: Option<PathBuf>,
    /// Creation only; optional larger verified factor base supplying special-q roots
    #[arg(long)]
    q_factor_base: Option<PathBuf>,
    /// Creation only; generate ordinary roots natively in an explicit prime interval
    #[arg(long, conflicts_with="q_factor_base", requires_all=["q_min","q_max"])]
    generate_q: bool,
    /// Creation only; omit conjugate q jobs only when their whole grids are proved equivalent
    #[arg(long)]
    frobenius_q: bool,
    /// Creation only; seed bounded cofactor attempts from residual norms, independently of grid orientation
    #[arg(long)]
    norm_cofactor_seeds: bool,
    /// Creation only; sample an exact strip near a real quadratic-norm root
    #[arg(long, conflicts_with = "frobenius_q")]
    quadratic_root: bool,
    /// Creation only; include proved maximal-order quadratic exceptional factors
    #[arg(long)]
    quadratic_exceptions: bool,
    #[arg(long, value_enum)]
    side: Option<FirstSide>,
    #[arg(long,value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    q_min: Option<u64>,
    #[arg(long,value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    q_max: Option<u64>,
    /// Creation only; maximum selected ordinary ideals (default 32)
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=4096))]
    jobs: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    radius: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    b_max: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(0..=2))]
    large_primes: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    large_prime_bound: Option<u64>,
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=1000000000))]
    cofactor_work: Option<u64>,
    #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u16).range(1..=64))]
    workers: u16,
    /// Shared execution budget, including child setup/replay; active work checkpoints on expiry
    #[arg(long,default_value_t=60,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
    /// Additional rows per child in this invocation; unfinished children resume next time
    #[arg(long,default_value_t=10000,value_parser=clap::value_parser!(u64).range(1..=1000000))]
    rows: u64,
    /// Per-child total journal budget, independent of the row/time caps
    #[arg(long,default_value_t=67108864,value_parser=clap::value_parser!(u64).range(4096..=1099511627776))]
    max_bytes: u64,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: String,
    template: Manifest,
    ideals: Vec<lattice::Plan>,
}
impl Plan {
    fn job(&self, index: usize) -> Manifest {
        let mut job = self.template.clone();
        job.method = if job.large_primes.is_some() {
            LATTICE_LARGE_METHOD
        } else {
            LATTICE_METHOD
        }
        .into();
        job.special_q = Some(self.ideals[index].clone());
        job
    }
    fn verify(&self) -> Result<VerifiedBase> {
        if self.schema != SCHEMA
            || self.ideals.is_empty()
            || self.ideals.len() > MAX_JOBS
            || self.template.quadratic_only()
            || self.template.special_q.is_some()
        {
            return Err("invalid special-q batch schema, template or job count".into());
        }
        let base = VerifiedBase::new(self.template.base().clone())?;
        let ctx = base.context(&self.template)?;
        let mut seen = BTreeSet::new();
        for (index, ideal) in self.ideals.iter().enumerate() {
            if !seen.insert((ideal.side, ideal.prime, ideal.root)) {
                return Err("duplicate special-q batch ideal".into());
            }
            ideal.verify(&self.template, &ctx.entries)?;
            if self.template.quadratic_root {
                sampling::Plan::new(&self.job(index), &ctx.model)?;
            }
            if ideal.prime > u64::from(self.template.factor_base.bound())
                && !ctx.large_ideal(ideal.side, ideal.prime, ideal.root)
            {
                return Err("batch ideal is not a proved ordinary prime root".into());
            }
        }
        Ok(base)
    }
    fn digest(&self) -> Result<String> {
        Ok(hex::encode(Sha256::digest(serde_json::to_vec(self)?)))
    }
}
fn child(directory: &Path, index: usize) -> PathBuf {
    directory.join("jobs").join(format!("{index:06}"))
}
fn load(directory: &Path) -> Result<(Plan, VerifiedBase)> {
    let plan: Plan = crate::sieve::read(&directory.join("batch.json"))?;
    let base = plan.verify()?;
    Ok((plan, base))
}
fn new_plan(args: &Args) -> Result<(Plan, VerifiedBase)> {
    let mut template = new_manifest(&super::Args {
        directory: args.directory.clone(),
        factor_base: args.factor_base.clone(),
        quadratic_only: false,
        quadratic_root: args.quadratic_root,
        quadratic_exceptions: args.quadratic_exceptions,
        sieve_first: None,
        special_q: None,
        special_q_side: None,
        special_q_root: None,
        radius: args.radius,
        b_max: args.b_max,
        large_primes: args.large_primes,
        large_prime_bound: args.large_prime_bound,
        cofactor_work: args.cofactor_work,
        seconds: args.seconds,
        rows: args.rows,
        max_bytes: args.max_bytes,
    })?;
    if args.norm_cofactor_seeds && template.large_primes.is_none() {
        return Err("--norm-cofactor-seeds requires --large-primes 1 or 2".into());
    }
    if (args.norm_cofactor_seeds || args.frobenius_q) && template.large_primes.is_some() {
        template.cofactor_seed = Some(CofactorSeed::NormV1);
    }
    let side = args.side.unwrap_or(FirstSide::Quadratic).index();
    let limit = args.jobs.unwrap_or(32) as usize;
    if args.frobenius_q {
        orbits::require_family(&template)?;
    }
    let ideals = if args.generate_q {
        Context::new(&template)?;
        generate::select(
            &template,
            side,
            args.q_min.ok_or("generated q requires --q-min")?,
            args.q_max.ok_or("generated q requires --q-max")?,
            limit,
            args.frobenius_q,
        )?
    } else {
        let roots = match &args.q_factor_base {
            Some(path) => FactorBase::load(path)?,
            None => template.factor_base.as_ref().clone(),
        };
        if roots.polynomial().digest()? != template.polynomial().digest()? {
            return Err("special-q roots and active factor base use different polynomials".into());
        }
        let lo = args.q_min.unwrap_or(3);
        let hi = args.q_max.unwrap_or(u64::from(roots.bound()));
        if lo > hi || hi > u64::from(roots.bound()) {
            return Err("special-q interval is empty or exceeds its verified root catalog".into());
        }
        let mut selected = Vec::new();
        for (q, r) in roots
            .entries(side)
            .into_iter()
            .filter(|&(q, _)| u64::from(q) >= lo && u64::from(q) <= hi)
        {
            let ideal = lattice::Plan::new(side, u64::from(q), u64::from(r))?;
            if !args.frobenius_q || orbits::keep(&ideal)? {
                selected.push(ideal);
                if selected.len() == limit {
                    break;
                }
            }
        }
        selected
    };
    if ideals.is_empty() {
        return Err("no ordinary special-q ideals in the selected interval".into());
    }
    let plan = Plan {
        schema: SCHEMA.into(),
        template,
        ideals,
    };
    let base = plan.verify()?;
    Ok((plan, base))
}
fn summary(
    plan: &Plan,
    identity: &str,
    states: &[Option<serde_json::Value>],
    errors: &[String],
    verified: bool,
) -> Result<serde_json::Value> {
    Ok(
        serde_json::json!({"schema":STATUS,"plan_sha256":identity,"curve":plan.template.polynomial().curve(),
        "planned_jobs":plan.ideals.len(),"finished_jobs":states.iter().flatten().filter(|s|s["grid_finished"]==true).count(),
        "rows":states.iter().flatten().filter_map(|s|s["rows"].as_u64()).sum::<u64>(),
        "jobs":states,"errors":errors,"journals_verified":verified,"complete_nfs":false}),
    )
}
fn creation_options(args: &Args) -> bool {
    args.generate_q
        || args.frobenius_q
        || args.norm_cofactor_seeds
        || args.quadratic_root
        || args.quadratic_exceptions
        || args.factor_base.is_some()
        || args.q_factor_base.is_some()
        || args.side.is_some()
        || args.q_min.is_some()
        || args.q_max.is_some()
        || args.jobs.is_some()
        || args.radius.is_some()
        || args.b_max.is_some()
        || args.large_primes.is_some()
        || args.large_prime_bound.is_some()
        || args.cofactor_work.is_some()
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&args.directory.join("batch.lock"))?;
    let path = args.directory.join("batch.json");
    let (plan, base) = if path.try_exists()? {
        if creation_options(&args) {
            return Err("resume uses the saved batch plan; omit creation options".into());
        }
        load(&args.directory)?
    } else {
        if args.directory.join("jobs").try_exists()?
            || args.directory.join("status.json").try_exists()?
        {
            return Err("batch children/status exist without a plan; refusing replacement".into());
        }
        let (plan, base) = new_plan(&args)?;
        runtime::atomic_json(&path, &plan)?;
        (plan, base)
    };
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let deadline = Instant::now() + Duration::from_secs(args.seconds);
    let next = AtomicUsize::new(0);
    let identity = plan.digest()?;
    let results = Mutex::new((vec![None; plan.ideals.len()], Vec::<String>::new()));
    runtime::atomic_json(
        &args.directory.join("status.json"),
        &summary(&plan, &identity, &vec![None; plan.ideals.len()], &[], false)?,
    )?;
    std::thread::scope(|scope| {
        for _ in 0..usize::from(args.workers).min(plan.ideals.len()) {
            let (args, plan, base, stop, next, results, identity) = (
                &args,
                &plan,
                &base,
                stop.clone(),
                &next,
                &results,
                &identity,
            );
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) && Instant::now() < deadline {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= plan.ideals.len() {
                        break;
                    }
                    let expected = plan.job(index);
                    let result = collect_with(
                        super::Args {
                            directory: child(&args.directory, index),
                            factor_base: None,
                            quadratic_only: false,
                            quadratic_root: false,
                            quadratic_exceptions: false,
                            sieve_first: Some(if plan.ideals[index].side == 0 {
                                FirstSide::Quartic
                            } else {
                                FirstSide::Quadratic
                            }),
                            special_q: None,
                            special_q_root: None,
                            special_q_side: None,
                            radius: None,
                            b_max: None,
                            large_primes: None,
                            large_prime_bound: None,
                            cofactor_work: None,
                            seconds: args.seconds,
                            rows: args.rows,
                            max_bytes: args.max_bytes,
                        },
                        stop.clone(),
                        deadline,
                        Some((&expected, base)),
                    );
                    let mut state = results.lock().expect("batch results lock poisoned");
                    match result {
                        Ok(value) => state.0[index] = Some(value),
                        Err(error) => {
                            state.1.push(format!("job {index}: {error}"));
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                    let saved = summary(plan, identity, &state.0, &state.1, false).and_then(|s| {
                        runtime::atomic_json(&args.directory.join("status.json"), &s)
                    });
                    if let Err(error) = saved {
                        state.1.push(format!("status publication: {error}"));
                        stop.store(true, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    let state = results
        .into_inner()
        .map_err(|_| "batch results lock poisoned")?;
    let report = summary(&plan, &identity, &state.0, &state.1, false)?;
    runtime::atomic_json(&args.directory.join("status.json"), &report)?;
    println!("{report}");
    if !state.1.is_empty() {
        return Err("special-q batch failed; valid journals are retained for resume".into());
    }
    Ok(())
}
fn inspect(
    directory: &Path,
    plan: &Plan,
    base: &VerifiedBase,
) -> Result<Vec<Option<serde_json::Value>>> {
    let mut states = Vec::new();
    for index in 0..plan.ideals.len() {
        let directory = child(directory, index);
        let _lock = runtime::JobLock::acquire(&directory.join("collection.lock"))?;
        if !directory.join("manifest.json").try_exists()? {
            if directory.join("relations.bin").try_exists()? {
                return Err("batch journal has no manifest".into());
            }
            states.push(None);
            continue;
        }
        let saved = super::load(&directory)?;
        let job = plan.job(index);
        if saved.digest()? != job.digest()? {
            return Err("batch child manifest differs from saved plan".into());
        }
        let ctx = base.context(&job)?;
        let log = journal::Log::open(&directory.join("relations.bin"), &job, &ctx, false)?;
        states.push(Some(status(&job, &log.state, "verified")));
    }
    Ok(states)
}
pub(in crate::sieve) fn status_file(directory: &Path) -> Result<()> {
    let lock = runtime::JobLock::try_acquire(&directory.join("batch.lock"))?;
    let (plan, base) = load(directory)?;
    let identity = plan.digest()?;
    let report = if lock.is_some() {
        summary(
            &plan,
            &identity,
            &inspect(directory, &plan, &base)?,
            &[],
            true,
        )?
    } else if !directory.join("status.json").try_exists()? {
        summary(&plan, &identity, &vec![None; plan.ideals.len()], &[], false)?
    } else {
        let mut cache: serde_json::Value = crate::sieve::read(&directory.join("status.json"))?;
        if cache["schema"] != STATUS || cache["plan_sha256"] != identity {
            return Err("batch status cache binding mismatch".into());
        }
        cache["journals_verified"] = false.into();
        cache
    };
    println!("{report}");
    Ok(())
}
pub(in crate::sieve) fn sources(directory: &Path) -> Result<Vec<PathBuf>> {
    let _lock = runtime::JobLock::acquire(&directory.join("batch.lock"))?;
    let (plan, base) = load(directory)?;
    Ok(inspect(directory, &plan, &base)?
        .into_iter()
        .enumerate()
        .filter(|(_, s)| {
            s.as_ref()
                .is_some_and(|v| v["rows"].as_u64().is_some_and(|r| r > 0))
        })
        .map(|(i, _)| child(directory, i))
        .collect())
}
/// Hold the plan lock throughout import; the reader compares each loaded child
/// against this exact expected job before using its rows.
pub(in crate::sieve) fn visit_sources(
    directory: &Path,
    visitor: &mut impl FnMut(&Path, &Manifest) -> Result<()>,
) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&directory.join("batch.lock"))?;
    let (plan, _base) = load(directory)?;
    for i in 0..plan.ideals.len() {
        let path = child(directory, i);
        if path.try_exists()? {
            visitor(&path, &plan.job(i))?;
        }
    }
    Ok(())
}
