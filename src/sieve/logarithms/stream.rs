//! Verify large campaigns into a bounded disk spool, deduplicate exact named
//! equations, peel the large-prime graph, then publish ordinary checked witnesses.
use super::*;
use crate::sieve::linear::Control;
use clap::Args as ClapArgs;
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
mod graph;
mod spool;
#[cfg(test)]
mod tests;

#[derive(ClapArgs)]
pub struct Args {
    #[arg(long,required_unless_present_any=["snapshots","batch"],num_args=1..)]
    relations: Vec<PathBuf>,
    /// Each portable input retains its own bounded byte, row and term limits
    #[arg(long,required_unless_present_any=["relations","batch"],num_args=1..)]
    snapshots: Vec<PathBuf>,
    /// Stopped batches; every present child must match its saved plan
    #[arg(long,num_args=1..)]
    batch: Vec<PathBuf>,
    /// Protect ideals through this prime from singleton peeling
    #[arg(long,value_parser=clap::value_parser!(u32).range(2..=1000000))]
    core_bound: u32,
    #[arg(long)]
    unit_maps: PathBuf,
    #[arg(long)]
    directory: PathBuf,
    /// Total supplied rows, including duplicate and zero equations
    #[arg(long,default_value_t=2000000,value_parser=clap::value_parser!(u32).range(1..=10000000))]
    max_rows: u32,
    /// Total supplied factor entries plus two exceptional entries per row
    #[arg(long,default_value_t=20000000,value_parser=clap::value_parser!(u32).range(1..=1000000000))]
    max_terms: u32,
    #[arg(long,default_value_t=1000000,value_parser=clap::value_parser!(u32).range(1..=10000000))]
    max_columns: u32,
    #[arg(long,default_value_t=4294967296,value_parser=clap::value_parser!(u64).range(4096..=1099511627776))]
    max_spool_bytes: u64,
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
struct Limits {
    rows: u32,
    terms: u32,
    columns: u32,
    spool_bytes: u64,
}
#[derive(Serialize, Default)]
struct Stats {
    input_sources: usize,
    input_rows: u64,
    input_supplied_terms: u64,
    zero_equations: u64,
    duplicate_equations: u64,
    unique_equations: usize,
    large_prime_columns: usize,
    large_prime_incidences: usize,
    discarded_equations: usize,
    retained_equations: usize,
    retained_supplied_terms: u64,
    spool_bytes: u64,
    protected_prime_bound: u32,
    mathematical_input_sha256: String,
}
struct Filter {
    normalizer: equation::Normalizer,
    spool: spool::Spool,
    graph: graph::Graph,
    manifests: Vec<relations::Manifest>,
    limits: Limits,
    bound: u32,
    maximum_base: u32,
    stats: Stats,
    input: Sha256,
}
impl Filter {
    fn new(
        proof: units::Witness,
        parent: &Path,
        limits: Limits,
        bound: u32,
        control: &Control,
    ) -> Result<Self> {
        let normalizer = equation::Normalizer::new_controlled(proof, control)?;
        let spool = spool::Spool::new(parent, limits.spool_bytes)?;
        let mut input = Sha256::new();
        input.update(b"ecdlp-participant/stream-filter-input/v1");
        Ok(Self {
            normalizer,
            spool,
            graph: graph::Graph::new(),
            manifests: Vec::new(),
            limits,
            bound,
            maximum_base: 0,
            stats: Stats::default(),
            input,
        })
    }
    fn source(&mut self, manifest: &relations::Manifest) -> Result<u32> {
        self.normalizer.check(manifest)?;
        if self.manifests.len() == 100000 {
            return Err("stream filter input source budget exceeded".into());
        }
        self.input.update([0]);
        self.input
            .update(relations::json_digest(manifest)?.as_bytes());
        self.maximum_base = self.maximum_base.max(manifest.base().bound());
        let i = self.manifests.len() as u32;
        self.manifests.push(manifest.clone());
        Ok(i)
    }
    fn row(&mut self, source: u32, row: &relations::Row) -> Result<()> {
        self.stats.input_rows += 1;
        self.stats.input_supplied_terms +=
            (row.powers.iter().map(Vec::len).sum::<usize>() + 2) as u64;
        if self.stats.input_rows > u64::from(self.limits.rows)
            || self.stats.input_supplied_terms > u64::from(self.limits.terms)
        {
            return Err(
                "stream filter supplied row/term budget exceeded before deduplication".into(),
            );
        }
        let bytes = serde_json::to_vec(row)?;
        self.input.update([1]);
        self.input.update((bytes.len() as u64).to_le_bytes());
        self.input.update(bytes);
        if let Some(key) = self.normalizer.equation(row)? {
            self.graph
                .add(&mut self.spool, key, source, row, self.bound, &self.limits)?;
        } else {
            self.stats.zero_equations += 1;
        }
        Ok(())
    }
    fn finish(mut self, control: &Control) -> Result<(sources::Data, Stats)> {
        control.check()?;
        if self.bound > self.maximum_base {
            return Err("core bound exceeds every input factor-base bound".into());
        }
        self.spool.sync()?;
        let live = self.graph.peel(control)?;
        let count = live.iter().filter(|&&v| v).count();
        let terms: u64 = self
            .graph
            .records
            .iter()
            .zip(&live)
            .filter(|(_, v)| **v)
            .map(|(m, _)| u64::from(m.terms))
            .sum();
        if count == 0 {
            return Err("no equations remain after pruning large-prime singletons; collect more connected relations".into());
        }
        if count > super::super::MAX_RELATION_ROWS
            || terms > super::super::MAX_RELATION_TERMS as u64
        {
            return Err("retained core exceeds portable output row/term limits; no core was truncated or published".into());
        }
        let mut selected: BTreeMap<u32, Vec<relations::Row>> = BTreeMap::new();
        for (i, &keep) in live.iter().enumerate() {
            control.check()?;
            if !keep {
                continue;
            }
            let record = self.spool.read(&self.graph.records[i])?;
            if self.normalizer.equation(&record.row)?.as_ref() != Some(&record.key) {
                return Err("filter spool equation disagrees with its row".into());
            }
            selected.entry(record.source).or_default().push(record.row);
        }
        let mut coalescer = relations::coalesce::Coalescer::new();
        for (source, rows) in selected {
            control.check()?;
            coalescer.push(Snapshot {
                manifest: self.manifests[source as usize].clone(),
                rows,
            })?;
        }
        let (selected, _) = coalescer.finish();
        let output = sources::Data::from_selected(selected, true)?;
        self.stats.input_sources = self.manifests.len();
        self.stats.unique_equations = self.graph.records.len();
        self.stats.duplicate_equations = self.graph.duplicates;
        self.stats.large_prime_columns = self.graph.columns();
        self.stats.large_prime_incidences = self.graph.incidences();
        self.stats.discarded_equations = live.len() - count;
        self.stats.retained_equations = count;
        self.stats.retained_supplied_terms = terms;
        self.stats.spool_bytes = self.spool.bytes;
        self.stats.protected_prime_bound = self.bound;
        self.stats.mathematical_input_sha256 = hex::encode(self.input.finalize());
        Ok((output, self.stats))
    }
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    if args.directory.try_exists()? {
        return Err("logarithm output directory already exists; refusing overwrite".into());
    }
    if !(1..=100000).contains(&(args.relations.len() + args.snapshots.len() + args.batch.len())) {
        return Err("stream filter requires 1–100000 input paths".into());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let control = Control::new(Instant::now() + Duration::from_secs(args.seconds), stop);
    let proof: units::Witness = crate::sieve::read(&args.unit_maps)?;
    let parent = args
        .directory
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let limits = Limits {
        rows: args.max_rows,
        terms: args.max_terms,
        columns: args.max_columns,
        spool_bytes: args.max_spool_bytes,
    };
    let mut filter = Filter::new(proof.clone(), parent, limits, args.core_bound, &control)?;
    let mut reader = relations::reader::Reader::default();
    let mut import = |path: &Path, expected: Option<(&relations::Manifest, bool)>| -> Result<()> {
        let mut source = None;
        reader.journal(path, expected, &control, &mut |manifest, row| {
            let i = if let Some(i) = source {
                i
            } else {
                let i = filter.source(manifest)?;
                source = Some(i);
                i
            };
            filter.row(i, row)
        })
    };
    for path in &args.relations {
        import(path, None)?;
    }
    for path in &args.batch {
        relations::batch::visit_sources(path, &mut |path, expected, shared| {
            import(path, Some((expected, shared)))
        })?;
    }
    for path in &args.snapshots {
        control.check()?;
        let input: sources::Data = crate::sieve::read(path)?;
        input.check_bounds()?;
        for snapshot in input.into_sources() {
            let mut source = None;
            reader.snapshot(snapshot, &control, &mut |manifest, row| {
                let i = if let Some(i) = source {
                    i
                } else {
                    let i = filter.source(manifest)?;
                    source = Some(i);
                    i
                };
                filter.row(i, row)
            })?;
        }
    }
    let (source, stats) = filter.finish(&control)?;
    let (system, context) = source.construct_controlled(proof, &control)?;
    if system.rows.len() != stats.retained_equations {
        return Err("published core does not preserve the selected equation count".into());
    }
    control.check()?;
    publish(&source, &system, &context, &args.directory)?;
    let mut result = status(&system, &context);
    result["stream_filter"] = serde_json::to_value(stats)?;
    println!("{result}");
    Ok(())
}
