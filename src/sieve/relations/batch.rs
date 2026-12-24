//! Parallel native special-q or disjoint row-band jobs, with child journals.
use super::*;
use std::io::Read;
use std::sync::{atomic::AtomicUsize, Mutex};
pub(super) mod generate;
mod orbits;
#[cfg(test)]
mod physical_tests;

const SCHEMA: &str = "ecdlp-participant/sieve-batch/v1";
const GRID_SCHEMA: &str = "ecdlp-participant/sieve-batch/v2";
const ADAPTIVE_SCHEMA: &str = "ecdlp-participant/sieve-batch/v3";
const PHYSICAL_SCHEMA: &str = "ecdlp-participant/sieve-batch/v4";
const STATUS: &str = "ecdlp-participant/sieve-batch-status/v1";
const MAX_JOBS: usize = 4096;

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    directory: PathBuf,
    /// Creation only; share one factor-base file across compact child manifests
    #[arg(long)]
    share_base: bool,
    /// Creation only; partition one physical grid into disjoint row bands
    #[arg(long, conflicts_with_all=["side", "q_factor_base", "generate_q", "q_min", "q_max", "frobenius_q"])]
    grid: bool,
    /// Creation only; saved in the batch for portable resume
    #[arg(long)]
    factor_base: Option<PathBuf>,
    /// Creation only; factor only quadratic norms for unit-class relations
    #[arg(long)]
    quadratic_only: bool,
    /// Creation only; optional larger verified factor base supplying special-q roots
    #[arg(long)]
    q_factor_base: Option<PathBuf>,
    /// Creation only; exact ordinary ideals, or nodes.json from a descent workspace
    #[arg(long, conflicts_with_all = ["grid", "q_factor_base", "generate_q", "side", "q_min", "q_max", "frobenius_q"])]
    q_ideals: Option<PathBuf>,
    /// Creation only; replay certified field logs and schedule only unknown ordinary ideals
    #[arg(long, conflicts_with = "grid")]
    missing_logs: Option<PathBuf>,
    /// Creation only; extend known coverage with a verified log-extension proof
    #[arg(long, requires = "missing_logs")]
    missing_log_extension: Option<PathBuf>,
    /// Creation only; generate ordinary roots natively in an explicit prime interval
    #[arg(long, conflicts_with="q_factor_base", requires_all=["q_min","q_max"])]
    generate_q: bool,
    /// Creation only; omit conjugate q jobs only when their whole grids are proved equivalent
    #[arg(long, conflicts_with = "quadratic_only")]
    frobenius_q: bool,
    /// Creation only; seed bounded cofactor attempts from residual norms, independently of grid orientation
    #[arg(long)]
    norm_cofactor_seeds: bool,
    /// Creation only; sample an exact strip near a real quadratic-norm root
    #[arg(long, conflicts_with = "frobenius_q")]
    quadratic_root: bool,
    /// Creation only; fit each q strip to the proved coordinate envelope before the job cap
    #[arg(long, requires = "quadratic_root", conflicts_with_all = ["grid", "frobenius_q"])]
    adaptive_q: bool,
    /// Creation only; fit q row ends inside this physical |a|,b bound before the job cap
    #[arg(long,conflicts_with_all=["grid","adaptive_q"],value_parser=clap::value_parser!(u32).range(1..=1000000))]
    physical_bound: Option<u32>,
    /// Creation only; include proved maximal-order quadratic exceptional factors
    #[arg(long)]
    quadratic_exceptions: bool,
    #[arg(long, value_enum)]
    side: Option<FirstSide>,
    #[arg(long,value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    q_min: Option<u64>,
    #[arg(long,value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    q_max: Option<u64>,
    /// Creation only; maximum jobs (default 32 ideals, or one grid band per worker)
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=4096))]
    jobs: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    radius: Option<u32>,
    /// Creation only; first grid row, inclusive (default 1)
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    b_min: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    b_max: Option<u32>,
    #[arg(long,value_parser=clap::value_parser!(u32).range(0..=3))]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    row_bands: Option<Vec<[u32; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    q_b_max: Option<Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    physical_bound: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    share_base: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QHint {
    side: usize,
    prime: u64,
    root: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QHintList {
    schema: String,
    ideals: Vec<QHint>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForestHint {
    id: String,
    column: ForestColumn,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForestColumn {
    kind: String,
    side: usize,
    prime: u64,
    root: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForestHintList {
    schema: String,
    plan_sha256: String,
    nodes: Vec<ForestHint>,
}
fn q_hints(path: &Path) -> Result<Vec<QHint>> {
    let mut raw = Vec::new();
    std::fs::File::open(path)?
        .take(1_048_577)
        .read_to_end(&mut raw)?;
    if raw.len() > 1_048_576 {
        return Err("special-q ideal list exceeds 1 MiB".into());
    }
    let value: serde_json::Value = serde_json::from_slice(&raw)?;
    let schema = value
        .get("schema")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let hints = match schema.as_deref() {
        Some("ecdlp-participant/sieve-q-ideals/v1") => {
            let list: QHintList = serde_json::from_value(value)?;
            if list.schema != "ecdlp-participant/sieve-q-ideals/v1" {
                return Err("invalid special-q ideal list schema".into());
            }
            list.ideals
        }
        Some("ecdlp-participant/recursive-field-jobs/v1") => {
            let list: ForestHintList = serde_json::from_value(value)?;
            if list.schema != "ecdlp-participant/recursive-field-jobs/v1"
                || list.plan_sha256.len() != 64
                || !list.plan_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("invalid recursive descent ideal list".into());
            }
            list.nodes
                .into_iter()
                .map(|node| {
                    if node.id.len() != 64 || !node.id.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err("invalid recursive descent ideal identifier".into());
                    }
                    if node.column.kind != "ideal" {
                        return Err("recursive descent node is not an ordinary ideal".into());
                    }
                    Ok(QHint {
                        side: node.column.side,
                        prime: node.column.prime,
                        root: node.column.root,
                    })
                })
                .collect::<Result<Vec<_>>>()?
        }
        _ => return Err("unsupported special-q ideal list schema".into()),
    };
    if hints.is_empty() || hints.len() > MAX_JOBS {
        return Err("special-q ideal list must contain 1–4096 ideals".into());
    }
    let mut seen = BTreeSet::new();
    for hint in &hints {
        if hint.side > 1
            || !(3..=1_000_000_000_000).contains(&hint.prime)
            || hint.root == 0
            || hint.root >= hint.prime
        {
            return Err("invalid ordinary special-q ideal in input list".into());
        }
        if !seen.insert((hint.side, hint.prime, hint.root)) {
            return Err("duplicate special-q ideal in input list".into());
        }
    }
    Ok(hints)
}
fn fit_end(
    template: &Manifest,
    ideal: &lattice::Plan,
    model: &norms::Model,
    bound: u32,
) -> Result<Option<u32>> {
    if template.quadratic_root {
        let job = ideal_job(template, ideal);
        if bound == 1_000_000 {
            sampling::Plan::fit_b_max(&job, model)
        } else {
            sampling::Plan::fit_b_max_with_limit(&job, model, bound)
        }
    } else {
        ideal.fit_b_max(template.radius, template.first_b(), template.b_max, bound)
    }
}
fn ideal_job(template: &Manifest, ideal: &lattice::Plan) -> Manifest {
    let mut job = template.clone();
    job.method = match (job.quadratic_only(), job.large_primes.is_some()) {
        (false, false) => LATTICE_METHOD,
        (false, true) => LATTICE_LARGE_METHOD,
        (true, false) => QUADRATIC_LATTICE_METHOD,
        (true, true) => QUADRATIC_LATTICE_LARGE_METHOD,
    }
    .into();
    job.special_q = Some(ideal.clone());
    job
}
fn template_context(base: &VerifiedBase, template: &Manifest, adaptive: bool) -> Result<Context> {
    let mut validation = template.clone();
    if adaptive {
        // This template is only a selection ceiling, never an executed strip.
        // Each actual child is bounded separately before the plan is saved.
        validation.quadratic_root = false;
    }
    base.context(&validation)
}
fn partition(first: u32, last: u32, maximum: usize) -> Result<Vec<[u32; 2]>> {
    if first == 0 || first > last || last > 1_000_000 || !(1..=MAX_JOBS).contains(&maximum) {
        return Err("invalid batch grid row range or job count".into());
    }
    let span = u64::from(last - first) + 1;
    let count = (maximum as u64).min(span);
    Ok((0..count)
        .map(|i| {
            [
                first + (span * i / count) as u32,
                first + (span * (i + 1) / count) as u32 - 1,
            ]
        })
        .collect())
}
impl Plan {
    fn len(&self) -> usize {
        self.row_bands.as_ref().map_or(self.ideals.len(), Vec::len)
    }
    fn job(&self, index: usize) -> Manifest {
        let mut job = self.template.clone();
        if let Some(bands) = &self.row_bands {
            job.b_min = Some(bands[index][0]);
            job.b_max = bands[index][1];
            return job;
        }
        job = ideal_job(&self.template, &self.ideals[index]);
        if let Some(ends) = &self.q_b_max {
            job.b_max = ends[index];
        }
        job
    }
    fn verify(&self) -> Result<VerifiedBase> {
        if let Some(bands) = &self.row_bands {
            if self.schema != GRID_SCHEMA
                || self.q_b_max.is_some()
                || self.physical_bound.is_some()
                || !self.ideals.is_empty()
                || self.template.special_q.is_some()
                || (self.template.large_primes.is_some() && self.template.cofactor_seed.is_none())
                || *bands != partition(self.template.first_b(), self.template.b_max, bands.len())?
            {
                return Err("invalid grid batch schema, template or complete row partition".into());
            }
            let base = VerifiedBase::new(self.template.base().clone())?;
            base.context(&self.template)?;
            // The verified whole-template coordinate envelope contains every
            // exact subrange. Each worker still validates its full child job.
            return Ok(base);
        }
        let adaptive = self.q_b_max.is_some();
        if self.schema
            != if self.physical_bound.is_some() {
                PHYSICAL_SCHEMA
            } else if adaptive {
                ADAPTIVE_SCHEMA
            } else {
                SCHEMA
            }
            || self.ideals.is_empty()
            || self.ideals.len() > MAX_JOBS
            || self.template.special_q.is_some()
            || (adaptive
                && ((!self.template.quadratic_root && self.physical_bound.is_none())
                    || (self.template.large_primes.is_some()
                        && self.template.cofactor_seed.is_none())
                    || self
                        .q_b_max
                        .as_ref()
                        .is_none_or(|ends| ends.len() != self.ideals.len())))
            || self
                .physical_bound
                .is_some_and(|bound| !(1..=1_000_000).contains(&bound) || !adaptive)
        {
            return Err("invalid special-q batch schema, template or job count".into());
        }
        let base = VerifiedBase::new(self.template.base().clone())?;
        let ctx = template_context(&base, &self.template, adaptive)?;
        let mut seen = BTreeSet::new();
        for (index, ideal) in self.ideals.iter().enumerate() {
            if !seen.insert((ideal.side, ideal.prime, ideal.root)) {
                return Err("duplicate special-q batch ideal".into());
            }
            ideal.verify(&self.job(index), &ctx.entries)?;
            if let Some(ends) = &self.q_b_max {
                let expected = fit_end(
                    &self.template,
                    ideal,
                    &ctx.model,
                    self.physical_bound.unwrap_or(1_000_000),
                )?;
                if expected != Some(ends[index]) {
                    return Err(
                        "adaptive q end differs from its canonical coordinate envelope".into(),
                    );
                }
            }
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
fn load(directory: &Path) -> Result<(Plan, VerifiedBase, Option<storage::Pool>)> {
    let plan: Plan = crate::sieve::read(&directory.join("batch.json"))?;
    let base = plan.verify()?;
    let pool = storage::Pool::open(directory, &base)?;
    if plan.share_base != pool.is_some() {
        return Err("batch storage policy differs from its saved plan".into());
    }
    Ok((plan, base, pool))
}
fn new_plan(args: &Args, deadline: Instant, stop: Arc<AtomicBool>) -> Result<(Plan, VerifiedBase)> {
    if args.grid && args.missing_logs.is_some() {
        return Err("--missing-logs requires an ordinary special-q batch, not --grid".into());
    }
    let mut template = new_manifest(&super::Args {
        directory: args.directory.clone(),
        factor_base: args.factor_base.clone(),
        quadratic_only: args.quadratic_only,
        quadratic_root: args.quadratic_root,
        quadratic_exceptions: args.quadratic_exceptions,
        sieve_first: None,
        special_q: None,
        special_q_side: None,
        special_q_root: None,
        radius: args.radius,
        b_min: args.b_min,
        b_max: args.b_max,
        large_primes: args.large_primes,
        large_prime_bound: args.large_prime_bound,
        cofactor_work: args.cofactor_work,
        seconds: args.seconds,
        rows: args.rows,
        max_bytes: args.max_bytes,
    })?;
    if args.norm_cofactor_seeds && template.large_primes.is_none() {
        return Err("--norm-cofactor-seeds requires --large-primes 1, 2 or 3".into());
    }
    if (args.norm_cofactor_seeds
        || args.frobenius_q
        || args.grid
        || args.adaptive_q
        || args.physical_bound.is_some())
        && template.large_primes.is_some()
    {
        template.cofactor_seed = Some(CofactorSeed::NormV1);
    }
    if args.grid {
        let bands = partition(
            template.first_b(),
            template.b_max,
            args.jobs.map_or(usize::from(args.workers), |n| n as usize),
        )?;
        let plan = Plan {
            schema: GRID_SCHEMA.into(),
            template,
            ideals: Vec::new(),
            row_bands: Some(bands),
            q_b_max: None,
            physical_bound: None,
            share_base: args.share_base,
        };
        let proof = plan.verify()?;
        return Ok((plan, proof));
    }
    let side = args.side.unwrap_or(FirstSide::Quadratic).index();
    let limit = args.jobs.unwrap_or(32) as usize;
    if args.frobenius_q {
        orbits::require_family(&template)?;
    }
    let coverage = args
        .missing_logs
        .as_ref()
        .map(|path| {
            crate::sieve::logarithms::values::ordinary_coverage(
                path,
                args.missing_log_extension.as_deref(),
                deadline,
                stop.clone(),
                usize::from(args.workers),
            )
        })
        .transpose()?;
    if let Some(known) = &coverage {
        if known.polynomial_sha256() != template.polynomial().digest()? {
            return Err(
                "missing-log bundle and special-q factor base use different polynomials".into(),
            );
        }
    }
    let adaptive_model = if args.adaptive_q || args.physical_bound.is_some() {
        let base = VerifiedBase::new(template.base().clone())?;
        Some(template_context(&base, &template, true)?.model)
    } else {
        None
    };
    let fits = |ideal: &lattice::Plan| -> Result<bool> {
        if let Some(known) = &coverage {
            if known.contains(ideal.side, ideal.prime, ideal.root)? {
                return Ok(false);
            }
        }
        match &adaptive_model {
            Some(model) => Ok(fit_end(
                &template,
                ideal,
                model,
                args.physical_bound.unwrap_or(1_000_000),
            )?
            .is_some()),
            None => Ok(true),
        }
    };
    let ideals = if let Some(path) = &args.q_ideals {
        let mut selected = Vec::new();
        for hint in q_hints(path)? {
            let ideal = lattice::Plan::new(hint.side, hint.prime, hint.root)?;
            if fits(&ideal)? {
                selected.push(ideal);
                if selected.len() == limit {
                    break;
                }
            }
        }
        selected
    } else if args.generate_q {
        let lo = args.q_min.ok_or("generated q requires --q-min")?;
        let hi = args.q_max.ok_or("generated q requires --q-max")?;
        if adaptive_model.is_some() || coverage.is_some() {
            generate::select_where(&template, side, lo, hi, limit, args.frobenius_q, fits)?
        } else {
            Context::new(&template)?;
            generate::select(&template, side, lo, hi, limit, args.frobenius_q)?
        }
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
            if (!args.frobenius_q || orbits::keep(&ideal)?) && fits(&ideal)? {
                selected.push(ideal);
                if selected.len() == limit {
                    break;
                }
            }
        }
        selected
    };
    if ideals.is_empty() {
        return Err("no ordinary special-q ideals fit the selected interval and geometry".into());
    }
    let q_b_max = adaptive_model
        .as_ref()
        .map(|model| {
            ideals
                .iter()
                .map(|ideal| {
                    fit_end(
                        &template,
                        ideal,
                        model,
                        args.physical_bound.unwrap_or(1_000_000),
                    )?
                    .ok_or_else(|| "selected adaptive q no longer fits".into())
                })
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let plan = Plan {
        schema: if args.physical_bound.is_some() {
            PHYSICAL_SCHEMA
        } else if args.adaptive_q {
            ADAPTIVE_SCHEMA
        } else {
            SCHEMA
        }
        .into(),
        template,
        ideals,
        row_bands: None,
        q_b_max,
        physical_bound: args.physical_bound,
        share_base: args.share_base,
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
        "planned_jobs":plan.len(),"finished_jobs":states.iter().flatten().filter(|s|s["grid_finished"]==true).count(),
        "rows":states.iter().flatten().filter_map(|s|s["rows"].as_u64()).sum::<u64>(),
        "jobs":states,"errors":errors,"journals_verified":verified,"complete_nfs":false}),
    )
}
fn creation_options(args: &Args) -> bool {
    args.share_base
        || args.quadratic_only
        || args.grid
        || args.adaptive_q
        || args.physical_bound.is_some()
        || args.generate_q
        || args.frobenius_q
        || args.norm_cofactor_seeds
        || args.quadratic_root
        || args.quadratic_exceptions
        || args.factor_base.is_some()
        || args.q_factor_base.is_some()
        || args.q_ideals.is_some()
        || args.missing_logs.is_some()
        || args.missing_log_extension.is_some()
        || args.side.is_some()
        || args.q_min.is_some()
        || args.q_max.is_some()
        || args.jobs.is_some()
        || args.radius.is_some()
        || args.b_max.is_some()
        || args.b_min.is_some()
        || args.large_primes.is_some()
        || args.large_prime_bound.is_some()
        || args.cofactor_work.is_some()
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&args.directory.join("batch.lock"))?;
    let path = args.directory.join("batch.json");
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let deadline = Instant::now() + Duration::from_secs(args.seconds);
    let (plan, base, pool) = if path.try_exists()? {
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
        let (plan, base) = new_plan(&args, deadline, stop.clone())?;
        let pool = if args.share_base {
            Some(storage::Pool::create(&args.directory, &base)?)
        } else {
            if storage::Pool::open(&args.directory, &base)?.is_some() {
                return Err("unfinished shared setup; repeat creation with --share-base".into());
            }
            None
        };
        runtime::atomic_json(&path, &plan)?;
        (plan, base, pool)
    };
    let next = AtomicUsize::new(0);
    let identity = plan.digest()?;
    let results = Mutex::new((vec![None; plan.len()], Vec::<String>::new()));
    runtime::atomic_json(
        &args.directory.join("status.json"),
        &summary(&plan, &identity, &vec![None; plan.len()], &[], false)?,
    )?;
    std::thread::scope(|scope| {
        for _ in 0..usize::from(args.workers).min(plan.len()) {
            let (args, plan, base, pool, stop, next, results, identity) = (
                &args,
                &plan,
                &base,
                pool.as_ref(),
                stop.clone(),
                &next,
                &results,
                &identity,
            );
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) && Instant::now() < deadline {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= plan.len() {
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
                            sieve_first: (!expected.quadratic_only())
                                .then(|| {
                                    plan.ideals.get(index).map(|ideal| {
                                        if ideal.side == 0 {
                                            FirstSide::Quartic
                                        } else {
                                            FirstSide::Quadratic
                                        }
                                    })
                                })
                                .flatten(),
                            special_q: None,
                            special_q_root: None,
                            special_q_side: None,
                            radius: None,
                            b_min: None,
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
                        Some((&expected, base, pool)),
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
        return Err("relation batch failed; valid journals are retained for resume".into());
    }
    Ok(())
}
fn inspect(
    directory: &Path,
    plan: &Plan,
    base: &VerifiedBase,
    pool: Option<&storage::Pool>,
) -> Result<Vec<Option<serde_json::Value>>> {
    let mut states = Vec::new();
    for index in 0..plan.len() {
        let directory = child(directory, index);
        let _lock = runtime::JobLock::acquire(&directory.join("collection.lock"))?;
        if !directory.join("manifest.json").try_exists()? {
            if directory.join("relations.bin").try_exists()? {
                return Err("batch journal has no manifest".into());
            }
            states.push(None);
            continue;
        }
        let saved = storage::load(&directory, pool)?;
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
    let (plan, base, pool) = load(directory)?;
    let identity = plan.digest()?;
    let report = if lock.is_some() {
        summary(
            &plan,
            &identity,
            &inspect(directory, &plan, &base, pool.as_ref())?,
            &[],
            true,
        )?
    } else if !directory.join("status.json").try_exists()? {
        summary(&plan, &identity, &vec![None; plan.len()], &[], false)?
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
    let (plan, base, pool) = load(directory)?;
    Ok(inspect(directory, &plan, &base, pool.as_ref())?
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
    visitor: &mut impl FnMut(&Path, &Manifest, bool) -> Result<()>,
) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&directory.join("batch.lock"))?;
    let (plan, _base, _pool) = load(directory)?;
    for i in 0..plan.len() {
        let path = child(directory, i);
        if path.join("manifest.json").try_exists()? {
            visitor(&path, &plan.job(i), plan.share_base)?;
        } else if path.join("relations.bin").try_exists()? {
            return Err("batch journal has no manifest".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod grid_tests {
    use super::*;
    #[test]
    fn adaptive_plan_rejects_noncanonical_ends_and_mode_changes() {
        let mut template = crate::sieve::relations::tests::job("ss-128", 1000);
        template.quadratic_root = true;
        template.radius = 32;
        template.b_max = 1_000_000;
        let base = VerifiedBase::new(template.base().clone()).unwrap();
        let ctx = template_context(&base, &template, true).unwrap();
        let ideals = generate::select_where(&template, 1, 3, 1000, 4, false, |ideal| {
            Ok(sampling::Plan::fit_b_max(&ideal_job(&template, ideal), &ctx.model)?.is_some())
        })
        .unwrap();
        let ends = ideals
            .iter()
            .map(|ideal| {
                sampling::Plan::fit_b_max(&ideal_job(&template, ideal), &ctx.model)
                    .unwrap()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(ends.iter().any(|&end| end < template.b_max));
        let original = Plan {
            schema: ADAPTIVE_SCHEMA.into(),
            template,
            ideals,
            row_bands: None,
            q_b_max: Some(ends),
            physical_bound: None,
            share_base: false,
        };
        original.verify().unwrap();
        for kind in 0..7 {
            let mut changed: Plan =
                serde_json::from_value(serde_json::to_value(&original).unwrap()).unwrap();
            match kind {
                0 => changed.q_b_max.as_mut().unwrap()[0] -= 1,
                1 => changed.q_b_max.as_mut().unwrap()[0] += 1,
                2 => {
                    changed.q_b_max.as_mut().unwrap().pop();
                }
                3 => changed.q_b_max = None,
                4 => changed.schema = SCHEMA.into(),
                5 => changed.template.quadratic_root = false,
                _ => changed.row_bands = Some(vec![[1, 2]]),
            }
            assert!(changed.verify().is_err());
        }
    }
    #[test]
    fn row_partitions_cover_boundaries_and_reject_gaps_overlaps_and_wrong_modes() {
        for (first, last) in [(1, 1), (7, 38), (999_999, 1_000_000), (1, 1_000_000)] {
            for count in [1, 2, 3, 64, 4096] {
                let bands = partition(first, last, count).unwrap();
                assert_eq!(bands.first().unwrap()[0], first);
                assert_eq!(bands.last().unwrap()[1], last);
                assert!(bands.windows(2).all(|b| b[0][1] + 1 == b[1][0]));
                assert_eq!(
                    bands
                        .iter()
                        .map(|b| u64::from(b[1] - b[0]) + 1)
                        .sum::<u64>(),
                    u64::from(last - first) + 1
                );
            }
        }
        assert!(partition(0, 10, 1).is_err());
        assert!(partition(2, 1, 1).is_err());
        assert!(partition(1, 1_000_001, 1).is_err());
        assert!(partition(1, 10, 0).is_err());
        let mut template = crate::sieve::relations::tests::job("ss-36", 257);
        template.b_min = Some(7);
        let bands = partition(7, template.b_max, 8).unwrap();
        let original = Plan {
            schema: GRID_SCHEMA.into(),
            template,
            ideals: Vec::new(),
            row_bands: Some(bands),
            q_b_max: None,
            physical_bound: None,
            share_base: false,
        };
        original.verify().unwrap();
        for kind in 0..6 {
            let mut changed: Plan =
                serde_json::from_value(serde_json::to_value(&original).unwrap()).unwrap();
            match kind {
                0 => changed.row_bands.as_mut().unwrap()[0][0] += 1,
                1 => changed.row_bands.as_mut().unwrap()[1][0] -= 1,
                2 => changed.row_bands.as_mut().unwrap().swap(0, 1),
                3 => changed.schema = SCHEMA.into(),
                4 => changed.row_bands.as_mut().unwrap().clear(),
                _ => changed.ideals.push(lattice::Plan::new(1, 101, 73).unwrap()),
            }
            assert!(changed.verify().is_err());
        }
    }
}
