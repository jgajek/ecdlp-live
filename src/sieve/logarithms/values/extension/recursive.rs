//! Bounded, persistent ordinary-ideal descent with strictly smaller unknowns.
//! A result is exported through the existing independently replayable extension.
use super::*;
use crate::{
    runtime,
    sieve::{
        factor_base::FactorBase,
        relations::descent::{Collector, Config},
    },
};
use num_traits::ToPrimitive;
use std::path::PathBuf;

pub(in crate::sieve) mod forest;

const PLAN: &str = "ecdlp-participant/recursive-ideal-descent/v1";
const ROSTER: &str = "ecdlp-participant/recursive-ideal-jobs/v1";
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    max_nodes: usize,
    max_depth: usize,
    rows_per_node: usize,
}
impl Limits {
    fn verify(&self) -> Result<()> {
        // A shared forest may deliberately have no descent jobs: it still
        // provides certified field-result caching and closed-roster search.
        if self.max_nodes > 1024
            || !(1..=32).contains(&self.max_depth)
            || !(1..=4096).contains(&self.rows_per_node)
        {
            return Err("invalid recursive descent resource limits".into());
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: String,
    base_record_sha256: String,
    polynomial_sha256: String,
    target: Column,
    factor_base: Arc<FactorBase>,
    collection: Config,
    max_nodes: usize,
    max_depth: usize,
    rows_per_node: usize,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Node {
    id: String,
    column: Column,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Roster {
    schema: String,
    plan_sha256: String,
    nodes: Vec<Node>,
}
#[derive(clap::Args)]
pub struct Args {
    #[command(flatten)]
    cpu: CpuArgs,
    #[arg(long)]
    logs: PathBuf,
    #[arg(long)]
    directory: PathBuf,
    /// Creation only; complete verified roots used by every child job
    #[arg(long)]
    factor_base: Option<PathBuf>,
    #[arg(long, value_enum)]
    side: Option<relations::FirstSide>,
    #[arg(long, value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    prime: Option<u64>,
    #[arg(long)]
    root: Option<u64>,
    #[arg(long, value_parser=clap::value_parser!(u32).range(1..=1000000))]
    radius: Option<u32>,
    #[arg(long, value_parser=clap::value_parser!(u32).range(1..=1000000))]
    b_max: Option<u32>,
    #[arg(long, value_parser=clap::value_parser!(u64).range(3..=1000000000000))]
    large_prime_bound: Option<u64>,
    #[arg(long, value_parser=clap::value_parser!(u32).range(1..=3))]
    large_primes: Option<u32>,
    #[arg(long, value_parser=clap::value_parser!(u64).range(1..=1000000000))]
    cofactor_work: Option<u64>,
    #[arg(long, value_parser=clap::value_parser!(u32).range(1..=64))]
    max_nodes: Option<u32>,
    #[arg(long, value_parser=clap::value_parser!(u32).range(1..=32))]
    max_depth: Option<u32>,
    #[arg(long, value_parser=clap::value_parser!(u32).range(1..=4096))]
    rows_per_node: Option<u32>,
    /// Shared cooperative budget including the verified precomputation replay
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
fn ideal(column: &Column) -> Result<(usize, u64, u64)> {
    match column {
        Column::Ideal { side, prime, root }
            if *side <= 1
                && (3..=1_000_000_000_000).contains(prime)
                && *root > 0
                && root < prime =>
        {
            Ok((*side, *prime, *root))
        }
        _ => Err("recursive descent requires an ordinary nonzero ideal root".into()),
    }
}
fn known(base: &Verified) -> Result<BTreeMap<Column, BigUint>> {
    let n = Supersingular::new(
        CurveId::from_str(base.context.unit_maps.polynomial().curve())
            .ok_or("unknown descent curve")?,
    )?
    .n;
    base.context
        .columns
        .iter()
        .cloned()
        .zip(&base.record.values)
        .map(|(column, value)| Ok((column, crate::sieve::number(value, &n)?)))
        .collect()
}
impl Plan {
    fn limits(&self) -> Limits {
        Limits {
            max_nodes: self.max_nodes,
            max_depth: self.max_depth,
            rows_per_node: self.rows_per_node,
        }
    }
    fn verify(&self, base: &Verified) -> Result<Collector> {
        if self.schema != PLAN
            || self.base_record_sha256 != digest(&base.record)?
            || self.polynomial_sha256 != base.context.unit_maps.polynomial().digest()?
            || self.polynomial_sha256 != self.factor_base.polynomial().digest()?
            || !(1..=64).contains(&self.max_nodes)
            || !(1..=32).contains(&self.max_depth)
            || !(1..=4096).contains(&self.rows_per_node)
        {
            return Err("invalid recursive descent plan, basis binding or resource limits".into());
        }
        let (side, p, r) = ideal(&self.target)?;
        if orbit(side, p, r)?.0 != self.target {
            return Err("recursive target is not its canonical ideal orbit".into());
        }
        if base.context.columns.contains(&self.target) {
            return Err("target ideal already has a certified base logarithm".into());
        }
        let collector = Collector::new(self.factor_base.clone(), &self.collection)?;
        if collector.job(side, p, r)?.is_none() {
            return Err("requested descent target cannot fit the saved geometry".into());
        }
        Ok(collector)
    }
}
struct Search {
    limits: Limits,
    directory: PathBuf,
    collector: Collector,
    normalizer: equation::Normalizer,
    roster: Roster,
    logs: BTreeMap<Column, BigUint>,
    sources: Vec<Snapshot>,
    failed: BTreeSet<(Column, usize, usize)>,
}
impl Search {
    fn register(&mut self, column: &Column) -> Result<Option<PathBuf>> {
        let id = digest(column)?;
        if let Some(node) = self.roster.nodes.iter().find(|n| n.id == id) {
            if node.column != *column {
                return Err("descent node identity collision".into());
            }
        } else {
            if self.roster.nodes.len() == self.limits.max_nodes {
                return Ok(None);
            }
            self.roster.nodes.push(Node {
                id: id.clone(),
                column: column.clone(),
            });
            runtime::atomic_json(&self.directory.join("nodes.json"), &self.roster)?;
        }
        Ok(Some(self.directory.join("jobs").join(id)))
    }
    fn resolve(
        &mut self,
        target: &Column,
        depth: usize,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        control.check()?;
        if let Some(value) = self.logs.get(target) {
            return Ok(Some(value.clone()));
        }
        if depth > self.limits.max_depth
            || self
                .failed
                .contains(&(target.clone(), depth, self.logs.len()))
        {
            return Ok(None);
        }
        let (side, p, r) = ideal(target)?;
        let Some(job) = self.collector.job(side, p, r)? else {
            return Ok(None);
        };
        let Some(directory) = self.register(target)? else {
            return Ok(None);
        };
        self.normalizer.check(&job)?;
        let mut progress = self.collector.progress(&directory, &job, control)?;
        if progress.source.rows.len() > self.limits.rows_per_node {
            return Err("descent journal exceeds its saved per-node row budget".into());
        }
        loop {
            control.check()?;
            let generation = self.logs.len();
            let mut choices = Vec::new();
            for (index, row) in progress.source.rows.iter().enumerate() {
                control.check()?;
                let Some(key) = self.normalizer.equation(row)? else {
                    continue;
                };
                let terms = key
                    .terms
                    .iter()
                    .map(|(c, v)| {
                        Ok((
                            c.clone(),
                            crate::sieve::number(v, &self.normalizer.units.order)?,
                        ))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let Some((_, coefficient)) = terms.iter().find(|(c, _)| c == target) else {
                    continue;
                };
                if coefficient.is_zero() {
                    continue;
                }
                let coefficient = (*coefficient).clone();
                let mut missing = terms
                    .iter()
                    .filter(|(c, _)| c != target && !self.logs.contains_key(c))
                    .map(|(c, _)| c.clone())
                    .collect::<Vec<_>>();
                // Known columns can have any prime. Every unknown child must
                // strictly decrease, including different roots at the same p.
                if missing
                    .iter()
                    .any(|c| !matches!(c,Column::Ideal { prime,.. } if *prime>=3 && *prime<p))
                {
                    continue;
                }
                missing.sort_by(|a, b| b.prime().cmp(&a.prime()).then(a.cmp(b)));
                missing.dedup();
                let largest = missing.iter().filter_map(Column::prime).max().unwrap_or(0);
                // A relation with fewer unknown children is less likely to
                // consume the immutable node budget on abandoned branches.
                // Keep physical row order as the deterministic final tie-break.
                choices.push((
                    missing.len(),
                    largest,
                    index,
                    key,
                    terms,
                    missing,
                    coefficient,
                ));
            }
            choices.sort_by_key(|(count, largest, index, ..)| (*count, *largest, *index));
            for (_, _, index, key, terms, missing, coefficient) in choices {
                let mut complete = true;
                for child in &missing {
                    if self.resolve(child, depth + 1, control)?.is_none() {
                        complete = false;
                        break;
                    }
                }
                if !complete {
                    continue;
                }
                let modulus = &self.normalizer.units.order;
                let mut value = crate::sieve::number(&key.right, modulus)?;
                for (column, coefficient) in &terms {
                    if column != target {
                        let logarithm = self
                            .logs
                            .get(column)
                            .ok_or("missing resolved descent dependency")?;
                        value = (value + modulus - coefficient * logarithm % modulus) % modulus;
                    }
                }
                value = value
                    * coefficient
                        .modinv(modulus)
                        .ok_or("noninvertible recursive descent coefficient")?
                    % modulus;
                self.logs.insert(target.clone(), value.clone());
                self.sources.push(Snapshot {
                    manifest: progress.source.manifest.clone(),
                    rows: vec![progress.source.rows[index].clone()],
                });
                if self.sources.len() > self.limits.max_nodes {
                    return Err("recursive descent source budget exceeded".into());
                }
                return Ok(Some(value));
            }
            // A later branch may have solved a dependency of an earlier row.
            if self.logs.len() != generation {
                continue;
            }
            if progress.cursor == progress.total
                || progress.source.rows.len() >= self.limits.rows_per_node
            {
                self.failed.insert((target.clone(), depth, self.logs.len()));
                return Ok(None);
            }
            let rows = (self.limits.rows_per_node - progress.source.rows.len()).min(16) as u64;
            let next = self.collector.advance(&directory, &job, rows, control)?;
            if next.cursor == progress.cursor {
                self.failed.insert((target.clone(), depth, self.logs.len()));
                return Ok(None);
            }
            progress = next;
        }
    }
}
fn creation(args: &Args) -> bool {
    args.factor_base.is_some()
        || args.side.is_some()
        || args.prime.is_some()
        || args.root.is_some()
        || args.radius.is_some()
        || args.b_max.is_some()
        || args.large_prime_bound.is_some()
        || args.large_primes.is_some()
        || args.cofactor_work.is_some()
        || args.max_nodes.is_some()
        || args.max_depth.is_some()
        || args.rows_per_node.is_some()
}
fn roster(directory: &Path, plan: &Plan, collector: &Collector) -> Result<Roster> {
    read_roster(
        directory,
        ROSTER,
        &digest(plan)?,
        plan.max_nodes,
        collector,
        Some(&plan.target),
    )
}
fn read_roster(
    directory: &Path,
    schema: &str,
    plan_hash: &str,
    max_nodes: usize,
    collector: &Collector,
    target: Option<&Column>,
) -> Result<Roster> {
    let path = directory.join("nodes.json");
    let roster: Roster = if path.try_exists()? {
        crate::sieve::read(&path)?
    } else {
        if directory.join("jobs").try_exists()? {
            return Err("descent jobs exist without their node roster".into());
        }
        Roster {
            schema: schema.into(),
            plan_sha256: plan_hash.into(),
            nodes: Vec::new(),
        }
    };
    if roster.schema != schema || roster.plan_sha256 != plan_hash || roster.nodes.len() > max_nodes
    {
        return Err("invalid recursive descent node roster".into());
    }
    let mut seen = BTreeSet::new();
    let target_prime = target.map(ideal).transpose()?.map(|(_, p, _)| p);
    for (index, node) in roster.nodes.iter().enumerate() {
        let (side, p, r) = ideal(&node.column)?;
        if node.id != digest(&node.column)?
            || !seen.insert(node.id.clone())
            || orbit(side, p, r)?.0 != node.column
            || collector.job(side, p, r)?.is_none()
            || (index == 0 && target.is_some_and(|t| node.column != *t))
            || (index != 0 && target_prime.is_some_and(|q| p >= q))
        {
            return Err("invalid, duplicate or changed recursive descent node".into());
        }
    }
    if directory.join("jobs").try_exists()? {
        for entry in fs::read_dir(directory.join("jobs"))? {
            let entry = entry?;
            if !entry.file_type()?.is_dir()
                || !seen.contains(&entry.file_name().to_string_lossy().to_string())
            {
                return Err("unregistered entry in recursive descent jobs".into());
            }
        }
    }
    Ok(roster)
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&args.directory.join("descent.lock"))?;
    if args.directory.join("forest.json").try_exists()? {
        return Err("prepared field-descent workspace cannot be used as a standalone ideal job; use --descent-directory on a target command".into());
    }
    let mut control = args.cpu.control(args.seconds)?;
    let base = load(&args.logs, &mut control)?;
    let path = args.directory.join("plan.json");
    let plan: Plan = if path.try_exists()? {
        if creation(&args) {
            return Err(
                "recursive descent resume uses the saved plan; omit creation options".into(),
            );
        }
        crate::sieve::read(&path)?
    } else {
        if args.directory.join("jobs").try_exists()?
            || args.directory.join("nodes.json").try_exists()?
            || args.directory.join("extension.json").try_exists()?
        {
            return Err(
                "recursive descent state exists without a plan; refusing replacement".into(),
            );
        }
        let factor_base = Arc::new(FactorBase::load(
            args.factor_base
                .as_deref()
                .ok_or("new descent requires --factor-base")?,
        )?);
        let side = match args.side.ok_or("new descent requires --side")? {
            relations::FirstSide::Quartic => 0,
            relations::FirstSide::Quadratic => 1,
        };
        let requested = Column::Ideal {
            side,
            prime: args.prime.ok_or("new descent requires --prime")?,
            root: args.root.ok_or("new descent requires --root")?,
        };
        let (_, prime, root) = ideal(&requested)?;
        let target = orbit(side, prime, root)?.0;
        let order = Supersingular::new(
            CurveId::from_str(base.record.curve.as_str()).ok_or("unknown descent curve")?,
        )?
        .n;
        let plan = Plan {
            schema: PLAN.into(),
            base_record_sha256: digest(&base.record)?,
            polynomial_sha256: base.context.unit_maps.polynomial().digest()?,
            target,
            collection: Config {
                radius: args.radius.unwrap_or(32),
                b_max: args.b_max.unwrap_or(64),
                large_prime_bound: args.large_prime_bound.unwrap_or(
                    u64::from(factor_base.bound())
                        .pow(2)
                        .min(1_000_000_000_000)
                        .min(order.to_u64().unwrap_or(u64::MAX) - 1),
                ),
                large_primes: args.large_primes.unwrap_or(3),
                cofactor_work: args.cofactor_work.unwrap_or(100000),
            },
            factor_base,
            max_nodes: args.max_nodes.unwrap_or(32) as usize,
            max_depth: args.max_depth.unwrap_or(8) as usize,
            rows_per_node: args.rows_per_node.unwrap_or(64) as usize,
        };
        plan.verify(&base)?;
        runtime::atomic_json(&path, &plan)?;
        plan
    };
    let collector = plan.verify(&base)?;
    let roster = roster(&args.directory, &plan, &collector)?;
    let out = args.directory.join("extension.json");
    if out.try_exists()? {
        let logs = additions(&base, &out, &control)?;
        let value = logs
            .get(&plan.target)
            .ok_or("saved extension does not resolve its requested target")?;
        println!(
            "{}",
            serde_json::json!({"verified":true,"target":plan.target,"logarithm":value.to_str_radix(16),"resumed":true,"complete_nfs":false})
        );
        return Ok(());
    }
    let mut search = Search {
        limits: plan.limits(),
        directory: args.directory.clone(),
        collector,
        normalizer: equation::Normalizer::new(base.context.unit_maps.clone())?,
        roster,
        logs: known(&base)?,
        sources: Vec::new(),
        failed: BTreeSet::new(),
    };
    let Some(value) = search.resolve(&plan.target, 1, &control)? else {
        println!(
            "{}",
            serde_json::json!({"verified":false,"target":plan.target,"registered_jobs":search.roster.nodes.len(),"new_ideal_logs":search.sources.len(),"complete_nfs":false})
        );
        return Err(
            "bounded recursive descent did not resolve the target; journals retained for resume"
                .into(),
        );
    };
    let proof = certify(&base, search.sources, &search.logs, &control)?;
    control.check()?;
    crate::save_new(&out, &proof)?;
    println!(
        "{}",
        serde_json::json!({"verified":true,"target":plan.target,"logarithm":value.to_str_radix(16),"registered_jobs":search.roster.nodes.len(),"new_ideal_logs":proof.steps.len(),"complete_nfs":false})
    );
    Ok(())
}
fn certify(
    base: &Verified,
    selected: Vec<Snapshot>,
    expected: &BTreeMap<Column, BigUint>,
    control: &linear::Control,
) -> Result<Proof> {
    // Original job journals retain search provenance. The portable certificate
    // only needs their checked mathematical rows, rewitnessed on one physical
    // grid per base. This avoids repeating a large root catalog at every node.
    let mut coalescer = relations::coalesce::Coalescer::new();
    for source in selected {
        control.check()?;
        coalescer.push(source)?;
    }
    let (sources, _) = coalescer.finish();
    let result = derive(base, &sources, false, false, control)?;
    if result.unresolved != 0 || expected.iter().any(|(c, v)| result.logs.get(c) != Some(v)) {
        return Err("recursive search and independent extension replay disagree".into());
    }
    let proof = Proof {
        schema: SCHEMA.into(),
        base_record_sha256: digest(&base.record)?,
        polynomial_sha256: base.context.unit_maps.polynomial().digest()?,
        sources,
        steps: result.steps.clone(),
        blocks: Vec::new(),
    };
    if serde_json::to_vec_pretty(&proof)?.len() as u64 + 1 > crate::sieve::MAX_BYTES {
        return Err("recursive extension exceeds 64 MiB".into());
    }
    control.check()?;
    Ok(proof)
}

#[cfg(test)]
mod tests;
