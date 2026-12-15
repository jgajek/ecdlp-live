//! A locked, shared ideal forest for successive field-target splits.
use super::*;
use crate::sieve::cofactor::{Batch, BatchResult};
use crate::sieve::logarithms::values::descent::cache::{Cache, Purpose};

const FOREST: &str = "ecdlp-participant/recursive-field-descent/v1";
const JOBS: &str = "ecdlp-participant/recursive-field-jobs/v1";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForestPlan {
    schema: String,
    base_record_sha256: String,
    polynomial_sha256: String,
    factor_base: Arc<FactorBase>,
    collection: Config,
    limits: Limits,
}
impl ForestPlan {
    fn verify(&self, base: &Verified) -> Result<Collector> {
        self.limits.verify()?;
        if self.schema != FOREST
            || self.base_record_sha256 != digest(&base.record)?
            || self.polynomial_sha256 != base.context.unit_maps.polynomial().digest()?
            || self.polynomial_sha256 != self.factor_base.polynomial().digest()?
        {
            return Err("recursive field workspace has a different basis or polynomial".into());
        }
        Collector::new(self.factor_base.clone(), &self.collection)
    }
}
#[derive(clap::Args)]
pub struct PrepareArgs {
    #[command(flatten)]
    cpu: CpuArgs,
    #[arg(long)]
    logs: PathBuf,
    #[arg(long)]
    factor_base: PathBuf,
    #[arg(long)]
    directory: PathBuf,
    #[arg(long,default_value_t=32,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    radius: u32,
    #[arg(long,default_value_t=64,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    b_max: u32,
    #[arg(long,value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    large_prime_bound: Option<u64>,
    #[arg(long,default_value_t=3,value_parser=clap::value_parser!(u32).range(1..=3))]
    large_primes: u32,
    /// Work per initial cofactor and per collected relation cofactor
    #[arg(long,default_value_t=100000,value_parser=clap::value_parser!(u64).range(1..=1000000000))]
    cofactor_work: u64,
    /// Total jobs across every field target using this workspace
    /// Zero keeps the certified answer cache without registering descent jobs.
    #[arg(long,default_value_t=64,value_parser=clap::value_parser!(u32).range(0..=1024))]
    max_nodes: u32,
    #[arg(long,default_value_t=12,value_parser=clap::value_parser!(u32).range(1..=32))]
    max_depth: u32,
    #[arg(long,default_value_t=64,value_parser=clap::value_parser!(u32).range(1..=4096))]
    rows_per_node: u32,
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
pub(in crate::sieve) fn prepare(args: PrepareArgs) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&args.directory.join("descent.lock"))?;
    for entry in [
        "forest.json",
        "plan.json",
        "nodes.json",
        "jobs",
        "extension.json",
        "field-results",
    ] {
        if args.directory.join(entry).try_exists()? {
            return Err("descent workspace state already exists; refusing replacement".into());
        }
    }
    let mut control = args.cpu.control(args.seconds)?;
    let base = load(&args.logs, &mut control)?;
    let factor_base = Arc::new(FactorBase::load(&args.factor_base)?);
    let order =
        Supersingular::new(CurveId::from_str(&base.record.curve).ok_or("unknown descent curve")?)?
            .n;
    let plan = ForestPlan {
        schema: FOREST.into(),
        base_record_sha256: digest(&base.record)?,
        polynomial_sha256: base.context.unit_maps.polynomial().digest()?,
        collection: Config {
            radius: args.radius,
            b_max: args.b_max,
            large_prime_bound: args.large_prime_bound.unwrap_or(
                u64::from(factor_base.bound())
                    .pow(2)
                    .min(1_000_000_000_000)
                    .min(order.to_u64().unwrap_or(u64::MAX) - 1),
            ),
            large_primes: args.large_primes,
            cofactor_work: args.cofactor_work,
        },
        limits: Limits {
            max_nodes: args.max_nodes as usize,
            max_depth: args.max_depth as usize,
            rows_per_node: args.rows_per_node as usize,
        },
        factor_base,
    };
    plan.verify(&base)?;
    control.check()?;
    runtime::atomic_json(&args.directory.join("forest.json"), &plan)?;
    println!(
        "{}",
        serde_json::json!({"verified":true,"base_record_sha256":plan.base_record_sha256,"plan_sha256":digest(&plan)?,"complete_nfs":false})
    );
    Ok(())
}
pub(in crate::sieve::logarithms::values) struct Forest {
    _lock: runtime::JobLock,
    base: Arc<Verified>,
    plan: ForestPlan,
    search: Search,
    cofactor: Batch,
    certified_sources: usize,
    poisoned: bool,
    field_results: Cache,
}
impl Forest {
    pub fn open(base: Arc<Verified>, directory: &Path, control: &linear::Control) -> Result<Self> {
        control.check()?;
        let lock = runtime::JobLock::acquire(&directory.join("descent.lock"))?;
        if directory.join("plan.json").try_exists()? {
            return Err("ordinary-ideal state is not a prepared field-descent workspace".into());
        }
        let plan: ForestPlan = crate::sieve::read(&directory.join("forest.json"))?;
        let collector = plan.verify(&base)?;
        let roster = read_roster(
            directory,
            JOBS,
            &digest(&plan)?,
            plan.limits.max_nodes,
            &collector,
            None,
        )?;
        let mut logs = known(&base)?;
        let mut sources = Vec::new();
        let path = directory.join("extension.json");
        if path.try_exists()? {
            let proof: Proof = crate::sieve::read(&path)?;
            if proof.schema != SCHEMA || !proof.blocks.is_empty() {
                return Err("field workspace requires a triangular extension".into());
            }
            let result = replay(&base, &proof, control)?;
            if result.unresolved != 0 {
                return Err("field workspace extension contains unresolved dependencies".into());
            }
            if result
                .logs
                .keys()
                .any(|c| !logs.contains_key(c) && !roster.nodes.iter().any(|n| n.column == *c))
            {
                return Err("field workspace extension resolves an unregistered ideal".into());
            }
            logs = result.logs;
            sources = proof.sources;
        }
        let certified_sources = sources.len();
        let normalizer = equation::Normalizer::new(base.context.unit_maps.clone())?;
        let limits = plan.limits;
        let field_results = Cache::new(
            directory.join("field-results"),
            base.context.unit_maps.polynomial().clone(),
        )?;
        Ok(Self {
            _lock: lock,
            base,
            plan,
            search: Search {
                limits,
                directory: directory.into(),
                collector,
                normalizer,
                roster,
                logs,
                sources,
                failed: BTreeSet::new(),
            },
            cofactor: Batch::new()?,
            certified_sources,
            poisoned: false,
            field_results,
        })
    }
    pub fn check(&self) -> Result<()> {
        if self.poisoned {
            return Err(
                "recursive workspace needs reopen after an interrupted or failed update".into(),
            );
        }
        Ok(())
    }
    pub fn logs(&self) -> &BTreeMap<Column, BigUint> {
        &self.search.logs
    }
    pub fn shift_progress(&self) -> (PathBuf, &str) {
        (
            self.search.directory.join("shift-progress.json"),
            &self.plan.base_record_sha256,
        )
    }
    pub fn cached_field(
        &self,
        input: &Fp2,
        purpose: Purpose,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        self.check()?;
        self.field_results.load(input, purpose, control)
    }
    pub fn remember_field(
        &self,
        input: &Fp2,
        value: &BigUint,
        purpose: Purpose,
        control: &linear::Control,
    ) -> Result<()> {
        self.check()?;
        self.field_results.store(input, value, purpose, control)
    }
    pub fn bound(&self) -> u64 {
        self.plan.collection.large_prime_bound
    }
    pub fn has_capacity(&self) -> bool {
        self.search.roster.nodes.len() < self.plan.limits.max_nodes
    }
    pub fn registered_primes(&self, side: usize) -> BTreeSet<u64> {
        self.search
            .roster
            .nodes
            .iter()
            .filter_map(|n| match n.column {
                Column::Ideal { side: s, prime, .. } if s == side => Some(prime),
                _ => None,
            })
            .collect()
    }
    pub fn factor(
        &self,
        n: &BigUint,
        control: &linear::Control,
    ) -> Result<Option<Vec<(u64, u32)>>> {
        let seed_bytes = Sha256::digest(n.to_bytes_be());
        let seed = u64::from_le_bytes(seed_bytes[..8].try_into().unwrap());
        match self.cofactor.factor_big(
            n,
            self.plan.collection.cofactor_work,
            seed,
            control.deadline(),
            control.stop_flag(),
        )? {
            BatchResult::Complete(factors) => Ok(Some(factors)),
            BatchResult::Unresolved => Ok(None),
            BatchResult::Stopped => {
                control.check()?;
                Err("recursive initial factorization stopped".into())
            }
        }
    }
    pub fn resolve(&mut self, targets: &[Column], control: &linear::Control) -> Result<bool> {
        self.check()?;
        self.poisoned = true;
        let result = self.resolve_inner(targets, control);
        if result.is_ok() {
            self.poisoned = false;
        }
        result
    }
    fn resolve_inner(&mut self, targets: &[Column], control: &linear::Control) -> Result<bool> {
        for target in targets {
            let (side, p, r) = ideal(target)?;
            if p > self.bound() || orbit(side, p, r)?.0 != *target {
                return Err("invalid or out-of-bound initial descent ideal".into());
            }
        }
        loop {
            let generation = self.search.logs.len();
            for target in targets {
                self.search.resolve(target, 1, control)?;
            }
            if self.search.logs.len() == generation {
                break;
            }
            if targets.iter().all(|c| self.search.logs.contains_key(c)) {
                break;
            }
        }
        // Even an unsuccessful root may discover useful checked children.
        // Only certified new knowledge is exported or returned to field lifts.
        if self.search.sources.len() != self.certified_sources {
            let proof = certify(
                &self.base,
                self.search.sources.clone(),
                &self.search.logs,
                control,
            )?;
            control.check()?;
            runtime::atomic_json(&self.search.directory.join("extension.json"), &proof)?;
            self.search.sources = proof.sources;
            self.certified_sources = self.search.sources.len();
        }
        Ok(targets.iter().all(|c| self.search.logs.contains_key(c)))
    }
}

#[cfg(test)]
mod tests;
