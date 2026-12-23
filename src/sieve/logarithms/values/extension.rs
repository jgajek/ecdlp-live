//! Certified relation-graph descent from an already verified logarithm basis.
//! Single-unknown implications and bounded full-rank components are certified.
use super::*;
use std::collections::{BTreeSet, VecDeque};
mod cycle;
pub(in crate::sieve) mod recursive;

const SCHEMA: &str = "ecdlp-participant/sieve-log-extension/v1";
const CYCLE_SCHEMA: &str = "ecdlp-participant/sieve-log-extension/v2";
const PARTIAL_SCHEMA: &str = "ecdlp-participant/sieve-log-extension/v3";
const MAX_SOURCES: usize = 64;
const MAX_ROWS: usize = 100000;
const MAX_TERMS: usize = 1000000;
// Only --compact-output may derive from a larger in-memory source. Published
// certificates remain subject to the normal 64 MiB read/write limit.
const MAX_COMPACT_SOURCE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_COMPACT_SOURCE_TERMS: usize = 2_000_000;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    source: usize,
    equation: usize,
    column: Column,
    logarithm: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    schema: String,
    base_record_sha256: String,
    polynomial_sha256: String,
    sources: Vec<Snapshot>,
    steps: Vec<Step>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocks: Vec<cycle::Block>,
}
struct Equation {
    source: usize,
    index: usize,
    terms: Vec<(Column, BigUint)>,
    rhs: BigUint,
}
struct Outcome {
    steps: Vec<Step>,
    logs: BTreeMap<Column, BigUint>,
    unresolved: usize,
    duplicates: usize,
    blocks: Vec<cycle::Block>,
}
fn schema_for_blocks(blocks: &[cycle::Block]) -> &'static str {
    if blocks.iter().any(|block| block.partial) {
        PARTIAL_SCHEMA
    } else if blocks.is_empty() {
        SCHEMA
    } else {
        CYCLE_SCHEMA
    }
}
fn peel(
    equations: &[Equation],
    mut logs: BTreeMap<Column, BigUint>,
    modulus: &BigUint,
    control: &linear::Control,
) -> Result<Outcome> {
    let mut adjacent: BTreeMap<Column, Vec<(usize, BigUint)>> = BTreeMap::new();
    let mut counts = Vec::with_capacity(equations.len());
    let mut right = Vec::with_capacity(equations.len());
    let mut queue = VecDeque::new();
    for (index, equation) in equations.iter().enumerate() {
        control.check()?;
        let mut rhs = equation.rhs.clone();
        let mut count = 0usize;
        for (column, coefficient) in &equation.terms {
            if let Some(value) = logs.get(column) {
                rhs = (rhs + modulus - coefficient * value % modulus) % modulus;
            } else {
                count += 1;
                adjacent
                    .entry(column.clone())
                    .or_default()
                    .push((index, coefficient.clone()));
            }
        }
        if count == 0 && !rhs.is_zero() {
            return Err("descent relation contradicts certified logarithms".into());
        }
        if count == 1 {
            queue.push_back(index);
        }
        counts.push(count);
        right.push(rhs);
    }
    let mut steps = Vec::new();
    while let Some(index) = queue.pop_front() {
        control.check()?;
        if counts[index] != 1 {
            continue;
        }
        let equation = &equations[index];
        let (column, coefficient) = equation
            .terms
            .iter()
            .find(|(c, _)| !logs.contains_key(c))
            .ok_or("inconsistent descent dependency count")?;
        if column.prime().is_none() {
            return Err("descent cannot invent a unit normalization".into());
        }
        let value = &right[index]
            * coefficient
                .modinv(modulus)
                .ok_or("noninvertible descent coefficient")?
            % modulus;
        logs.insert(column.clone(), value.clone());
        steps.push(Step {
            source: equation.source,
            equation: equation.index,
            column: column.clone(),
            logarithm: value.to_str_radix(16),
        });
        for (i, (row, coefficient)) in adjacent
            .get(column)
            .ok_or("missing descent adjacency")?
            .iter()
            .enumerate()
        {
            if i % 64 == 0 {
                control.check()?;
            }
            right[*row] = (&right[*row] + modulus - coefficient * &value % modulus) % modulus;
            counts[*row] = counts[*row]
                .checked_sub(1)
                .ok_or("descent dependency underflow")?;
            if counts[*row] == 0 && !right[*row].is_zero() {
                return Err("descent relation contradicts reconstructed logarithms".into());
            }
            if counts[*row] == 1 {
                queue.push_back(*row);
            }
        }
    }
    let unresolved = adjacent.keys().filter(|c| !logs.contains_key(*c)).count();
    Ok(Outcome {
        steps,
        logs,
        unresolved,
        duplicates: 0,
        blocks: Vec::new(),
    })
}
fn derive(
    base: &Verified,
    sources: &[Snapshot],
    cycles: bool,
    partial: bool,
    control: &linear::Control,
) -> Result<Outcome> {
    derive_bounded(
        base,
        sources,
        cycles,
        partial,
        crate::sieve::MAX_BYTES,
        MAX_TERMS,
        control,
    )
}
fn derive_bounded(
    base: &Verified,
    sources: &[Snapshot],
    cycles: bool,
    partial: bool,
    source_byte_limit: u64,
    source_term_limit: usize,
    control: &linear::Control,
) -> Result<Outcome> {
    if sources.is_empty() || sources.len() > MAX_SOURCES {
        return Err("descent requires 1–64 relation sources".into());
    }
    let modulus = Supersingular::new(
        CurveId::from_str(base.context.unit_maps.polynomial().curve())
            .ok_or("unknown descent curve")?,
    )?
    .n;
    let polynomial = base.context.unit_maps.polynomial().digest()?;
    let known: BTreeMap<_, _> = base
        .context
        .columns
        .iter()
        .cloned()
        .zip(
            base.record
                .values
                .iter()
                .map(|v| crate::sieve::number(v, &modulus)),
        )
        .map(|(c, v)| v.map(|v| (c, v)))
        .collect::<Result<_>>()?;
    let mut equations: Vec<Equation> = Vec::new();
    let mut seen: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let (mut rows, mut terms, mut bytes, mut duplicates) = (0, 0, 0, 0);
    for (source_index, source) in sources.iter().enumerate() {
        control.check()?;
        bytes += serde_json::to_vec(source)?.len();
        rows += source.rows.len();
        terms += source
            .rows
            .iter()
            .map(|r| r.powers.iter().map(Vec::len).sum::<usize>() + 2)
            .sum::<usize>();
        if bytes as u64 > source_byte_limit || rows > MAX_ROWS || terms > source_term_limit {
            return Err(format!(
                "descent source budget exceeded: {bytes}/{source_byte_limit} bytes, {rows}/{MAX_ROWS} rows, {terms}/{source_term_limit} terms"
            )
            .into());
        }
        source.verify_controlled(control)?;
        if source.manifest.polynomial().digest()? != polynomial {
            return Err("descent and base logarithms use different polynomials".into());
        }
        let (system, context) = construct_many_controlled(
            std::slice::from_ref(source),
            base.context.unit_maps.clone(),
            false,
            None,
            control,
        )?;
        for (index, (row, rhs)) in system
            .rows
            .iter()
            .zip(system.rhs.as_ref().ok_or("missing descent RHS")?)
            .enumerate()
        {
            control.check()?;
            let terms: Vec<_> = row
                .iter()
                .map(|(c, v)| Ok((context.columns[*c].clone(), v.residue(&modulus)?)))
                .collect::<Result<_>>()?;
            let rhs = crate::sieve::number(rhs, &modulus)?;
            let key = digest(&(
                terms
                    .iter()
                    .map(|(c, v)| (c, v.to_str_radix(16)))
                    .collect::<Vec<_>>(),
                rhs.to_str_radix(16),
            ))?;
            // Hashes index candidates only. Exact comparison preserves semantics
            // even if two distinct equations were to have the same hash.
            if seen.get(&key).is_some_and(|indices| {
                indices
                    .iter()
                    .any(|&i| equations[i].terms == terms && equations[i].rhs == rhs)
            }) {
                duplicates += 1;
                continue;
            }
            seen.entry(key).or_default().push(equations.len());
            equations.push(Equation {
                source: source_index,
                index,
                terms,
                rhs,
            });
        }
    }
    let mut outcome = peel(&equations, known, &modulus, control)?;
    if partial {
        cycle::finish_partial(&equations, &mut outcome, &modulus, control)?;
    } else if cycles {
        cycle::finish(&equations, &mut outcome, &modulus, control)?;
    }
    outcome.duplicates = duplicates;
    Ok(outcome)
}
fn replay(base: &Verified, proof: &Proof, control: &linear::Control) -> Result<Outcome> {
    if !((proof.schema == SCHEMA && proof.blocks.is_empty())
        || (proof.schema == CYCLE_SCHEMA
            && !proof.blocks.is_empty()
            && proof.blocks.iter().all(|b| !b.partial))
        || (proof.schema == PARTIAL_SCHEMA && proof.blocks.iter().any(|b| b.partial)))
        || proof.base_record_sha256 != digest(&base.record)?
        || proof.polynomial_sha256 != base.context.unit_maps.polynomial().digest()?
        || proof.steps.len() + proof.blocks.iter().map(|b| b.columns.len()).sum::<usize>() == 0
        || proof.steps.len() + proof.blocks.iter().map(|b| b.columns.len()).sum::<usize>()
            > MAX_ROWS
    {
        return Err("invalid descent extension schema, base binding or step count".into());
    }
    let result = derive(
        base,
        &proof.sources,
        proof.schema != SCHEMA,
        proof.schema == PARTIAL_SCHEMA,
        control,
    )?;
    if proof.steps != result.steps || proof.blocks != result.blocks {
        return Err("descent dependency, ideal or logarithm replay mismatch".into());
    }
    control.check()?;
    Ok(result)
}
fn compact_proof(
    base: &Verified,
    proof: &Proof,
    control: &linear::Control,
) -> Result<(Proof, usize, usize)> {
    let original = replay(base, proof, control)?;
    compact_proof_from_outcome(base, proof, &original, control)
}
fn compact_proof_from_outcome(
    base: &Verified,
    proof: &Proof,
    original: &Outcome,
    control: &linear::Control,
) -> Result<(Proof, usize, usize)> {
    let original_rows = proof.sources.iter().map(|source| source.rows.len()).sum();
    let mut needed = vec![BTreeSet::new(); proof.sources.len()];
    for step in &proof.steps {
        needed
            .get_mut(step.source)
            .ok_or("descent step source exceeds certificate")?
            .insert(step.equation);
    }
    for block in &proof.blocks {
        for pivot in &block.pivots {
            needed
                .get_mut(pivot.source)
                .ok_or("descent pivot source exceeds certificate")?
                .insert(pivot.equation);
        }
    }
    let mut sources = Vec::new();
    for (source, equations) in proof.sources.iter().zip(needed) {
        control.check()?;
        if equations.is_empty() {
            continue;
        }
        let (_, context) = construct_many_controlled(
            std::slice::from_ref(source),
            base.context.unit_maps.clone(),
            true,
            None,
            control,
        )?;
        let references = &context
            .aggregation
            .as_ref()
            .ok_or("missing source equation provenance")?
            .equation_sources;
        let mut rows = BTreeSet::new();
        for equation in equations {
            control.check()?;
            let reference = references
                .get(equation)
                .ok_or("descent step equation exceeds its source")?;
            if reference.source != 0 {
                return Err("descent step equation has incorrect source provenance".into());
            }
            rows.insert(reference.row);
        }
        sources.push(Snapshot {
            manifest: source.manifest.clone(),
            rows: rows
                .into_iter()
                .map(|row| {
                    source
                        .rows
                        .get(row)
                        .cloned()
                        .ok_or("descent witness row exceeds its source".into())
                })
                .collect::<Result<_>>()?,
        });
    }
    let retained_rows = sources.iter().map(|source| source.rows.len()).sum();
    let result = derive(
        base,
        &sources,
        !proof.blocks.is_empty(),
        proof.schema == PARTIAL_SCHEMA,
        control,
    )?;
    let certified = result.steps.len()
        + result
            .blocks
            .iter()
            .map(|block| block.columns.len())
            .sum::<usize>();
    let original_certified = original.steps.len()
        + original
            .blocks
            .iter()
            .map(|block| block.columns.len())
            .sum::<usize>();
    if result.logs != original.logs || certified != original_certified {
        return Err("compact descent witnesses did not preserve all certified logs".into());
    }
    Ok((
        Proof {
            schema: schema_for_blocks(&result.blocks).into(),
            base_record_sha256: proof.base_record_sha256.clone(),
            polynomial_sha256: proof.polynomial_sha256.clone(),
            sources,
            steps: result.steps,
            blocks: result.blocks,
        },
        original_rows,
        retained_rows,
    ))
}
fn status(result: &Outcome) -> serde_json::Value {
    serde_json::json!({"verified":true,"new_ideal_logs":result.steps.len()+result.blocks.iter().map(|b|b.columns.len()).sum::<usize>(),"cyclic_blocks":result.blocks.len(),"unresolved_ideals":result.unresolved,"duplicate_equations":result.duplicates,"complete_nfs":false})
}
#[derive(clap::Args)]
pub struct Args {
    #[command(flatten)]
    cpu: CpuArgs,
    #[arg(long)]
    logs: std::path::PathBuf,
    /// One or more stopped relation journals, including special-q jobs
    #[arg(long, required_unless_present_any=["snapshots", "batch"], num_args=1..)]
    relations: Vec<std::path::PathBuf>,
    /// Portable source.json snapshots; every supplied row is mathematically replayed
    #[arg(long, required_unless_present_any=["relations", "batch"], num_args=1..)]
    snapshots: Vec<std::path::PathBuf>,
    /// Stopped batches; requires --coalesce-sources and checks every child against its plan
    #[arg(long, num_args=1..)]
    batch: Vec<std::path::PathBuf>,
    /// Include and replay a prior certified extension before deriving new values
    #[arg(long)]
    previous_extension: Option<std::path::PathBuf>,
    /// Verify and coalesce physical rows before deriving a bounded certificate
    #[arg(long)]
    coalesce_sources: bool,
    /// Derive from up to 128 MiB / 2 million verified-source terms, then publish only certified-log witnesses
    #[arg(long)]
    compact_output: bool,
    #[arg(long)]
    out: std::path::PathBuf,
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
#[derive(clap::Args)]
pub struct CompactArgs {
    #[command(flatten)]
    cpu: CpuArgs,
    #[arg(long)]
    logs: std::path::PathBuf,
    #[arg(long)]
    certificate: std::path::PathBuf,
    #[arg(long)]
    out: std::path::PathBuf,
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
pub(in crate::sieve) fn compact(args: CompactArgs) -> Result<()> {
    if args.out.try_exists()? {
        return Err("compact descent extension already exists; refusing overwrite".into());
    }
    let mut control = args.cpu.control(args.seconds)?;
    let base = load(&args.logs, &mut control)?;
    let proof: Proof = crate::sieve::read(&args.certificate)?;
    let (compact, original_rows, retained_rows) = compact_proof(&base, &proof, &control)?;
    control.check()?;
    let bytes = serde_json::to_vec(&compact)?;
    if bytes.len() as u64 + 1 > crate::sieve::MAX_BYTES {
        return Err("compact descent extension exceeds 64 MiB".into());
    }
    crate::save_new_bytes(&args.out, bytes)?;
    println!(
        "{}",
        serde_json::json!({
            "verified":true,
            "original_rows":original_rows,
            "retained_rows":retained_rows,
            "new_ideal_logs":compact.steps.len()+compact.blocks.iter().map(|block|block.columns.len()).sum::<usize>(),
            "cyclic_blocks":compact.blocks.len(),
            "complete_nfs":false,
        })
    );
    Ok(())
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    if args.out.try_exists()? {
        return Err("descent extension already exists; refusing overwrite".into());
    }
    if args.relations.len() + args.snapshots.len() + args.batch.len() == 0 {
        return Err("descent requires relation journals, snapshots or batches".into());
    }
    if (!args.batch.is_empty() || args.previous_extension.is_some()) && !args.coalesce_sources {
        return Err("--batch and --previous-extension require --coalesce-sources".into());
    }
    if !args.coalesce_sources && args.relations.len() + args.snapshots.len() > MAX_SOURCES {
        return Err("descent requires 1–64 relation journals".into());
    }
    let mut control = args.cpu.control(args.seconds)?;
    let base = load(&args.logs, &mut control)?;
    let (sources, previous) = if args.coalesce_sources {
        let mut combined = relations::coalesce::Coalescer::new();
        let previous = if let Some(path) = &args.previous_extension {
            control.check()?;
            let proof: Proof = crate::sieve::read(path)?;
            let result = replay(&base, &proof, &control)?;
            for source in proof.sources {
                control.check()?;
                combined.push(source)?;
            }
            Some(result.logs)
        } else {
            None
        };
        for directory in &args.relations {
            control.check()?;
            combined.push(relations::snapshot(directory)?)?;
        }
        let mut reader = relations::reader::Reader::default();
        for directory in &args.batch {
            relations::batch::visit_sources(directory, &mut |path, expected, shared| {
                let mut source: Option<Snapshot> = None;
                reader.journal(
                    path,
                    Some((expected, shared)),
                    &control,
                    &mut |manifest, row| {
                        let snapshot = source.get_or_insert_with(|| Snapshot {
                            manifest: manifest.clone(),
                            rows: Vec::new(),
                        });
                        snapshot.rows.push(row.clone());
                        Ok(())
                    },
                )?;
                if let Some(source) = source {
                    combined.push(source)?;
                }
                Ok(())
            })?;
        }
        for path in &args.snapshots {
            control.check()?;
            let input: super::super::sources::Data = crate::sieve::read(path)?;
            input.check_bounds()?;
            for source in input.into_sources() {
                control.check()?;
                combined.push(source)?;
            }
        }
        (combined.finish().0, previous)
    } else {
        let mut sources = Vec::new();
        let mut bytes = 0;
        for directory in &args.relations {
            control.check()?;
            let source = relations::snapshot(directory)?;
            bytes += serde_json::to_vec(&source)?.len();
            if bytes as u64 > crate::sieve::MAX_BYTES {
                return Err("descent source payload exceeds 64 MiB".into());
            }
            sources.push(source);
        }
        for path in &args.snapshots {
            control.check()?;
            let source: Snapshot = crate::sieve::read(path)?;
            bytes += serde_json::to_vec(&source)?.len();
            if bytes as u64 > crate::sieve::MAX_BYTES {
                return Err("descent source payload exceeds 64 MiB".into());
            }
            sources.push(source);
        }
        (sources, None)
    };
    let result = if args.compact_output {
        derive_bounded(
            &base,
            &sources,
            true,
            true,
            MAX_COMPACT_SOURCE_BYTES,
            MAX_COMPACT_SOURCE_TERMS,
            &control,
        )?
    } else {
        derive(&base, &sources, true, true, &control)?
    };
    if previous.as_ref().is_some_and(|known| {
        known
            .iter()
            .any(|(column, value)| result.logs.get(column) != Some(value))
    }) {
        return Err("new descent sources disagree with the previous extension".into());
    }
    if result.steps.is_empty() && result.blocks.is_empty() {
        return Err(
            "no certified descent implications; unresolved components supply no logarithms".into(),
        );
    }
    let proof = Proof {
        schema: schema_for_blocks(&result.blocks).into(),
        base_record_sha256: digest(&base.record)?,
        polynomial_sha256: base.context.unit_maps.polynomial().digest()?,
        sources,
        steps: result.steps.clone(),
        blocks: result.blocks.clone(),
    };
    control.check()?;
    let (proof, compact_rows) = if args.compact_output {
        let (compact, original_rows, retained_rows) =
            compact_proof_from_outcome(&base, &proof, &result, &control)?;
        (compact, Some((original_rows, retained_rows)))
    } else {
        (proof, None)
    };
    let bytes = serde_json::to_vec(&proof)?;
    if bytes.len() as u64 + 1 > crate::sieve::MAX_BYTES {
        return Err("descent extension exceeds 64 MiB".into());
    }
    crate::save_new_bytes(&args.out, bytes)?;
    let mut report = status(&result);
    if let Some((original_rows, retained_rows)) = compact_rows {
        report["original_rows"] = original_rows.into();
        report["retained_rows"] = retained_rows.into();
    }
    println!("{report}");
    Ok(())
}
pub(in crate::sieve) fn verify_file(
    logs: &Path,
    certificate: &Path,
    seconds: u64,
    cpu: CpuArgs,
) -> Result<()> {
    let mut control = cpu.control(seconds)?;
    let base = load(logs, &mut control)?;
    let proof: Proof = crate::sieve::read(certificate)?;
    let result = replay(&base, &proof, &control)?;
    println!("{}", status(&result));
    Ok(())
}
pub(super) fn additions(
    base: &Verified,
    certificate: &Path,
    control: &linear::Control,
) -> Result<BTreeMap<Column, BigUint>> {
    let proof: Proof = crate::sieve::read(certificate)?;
    let mut result = replay(base, &proof, control)?;
    let additions = proof
        .steps
        .iter()
        .map(|s| &s.column)
        .chain(proof.blocks.iter().flat_map(|b| b.columns.iter()))
        .map(|column| {
            Ok((
                column.clone(),
                result
                    .logs
                    .remove(column)
                    .ok_or("missing reconstructed logarithm")?,
            ))
        })
        .collect::<Result<_>>()?;
    eprintln!(
        "Field-log extension: {}",
        serde_json::json!({"sha256":digest(&proof)?,"new_ideal_logs":proof.steps.len()+proof.blocks.iter().map(|b|b.columns.len()).sum::<usize>(),"cyclic_blocks":proof.blocks.len()})
    );
    Ok(additions)
}

#[cfg(test)]
mod tests;
