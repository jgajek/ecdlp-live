//! Verified NFS equations and uniquely reconstructed virtual ideal logarithms.
//! Frobenius eigenprojections permit signed ideal orbits and remove J/ramified2.
mod core;
mod equation;
mod sources;
pub(super) mod stream;
pub(super) mod values;
use super::{
    relations::{self, Snapshot},
    units, Coefficient, System, MODULAR_SYSTEM,
};
use crate::{
    pairing::{Fp2, Supersingular},
    Result,
};
use ecdlp_core::curves::CurveId;
use num_bigint::{BigInt, BigUint};
use num_traits::{One, Zero};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
const SCHEMA: &str = "ecdlp-participant/sieve-log-system/v1";
const MULTI_SCHEMA: &str = "ecdlp-participant/sieve-log-system/v2";
const METHOD: &str = "phi8-frobenius-anti-log/v1";
const EXCEPTIONAL_METHOD: &str = "phi8-frobenius-anti-log/v2";
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum Column {
    Ideal { side: usize, prime: u64, root: u64 },
    QuadraticExceptional { prime: u64 },
    QuadraticUnit {},
}
impl Column {
    fn prime(&self) -> Option<u64> {
        match self {
            Self::Ideal { prime, .. } | Self::QuadraticExceptional { prime } => Some(*prime),
            Self::QuadraticUnit {} => None,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Context {
    schema: String,
    method: String,
    source_sha256: String,
    system_sha256: String,
    unit_maps: units::Witness,
    field_generator: [String; 2],
    columns: Vec<Column>,
    source_rows: usize,
    zero_rows: usize,
    duplicate_rows: usize,
    full_field_logs_certified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aggregation: Option<sources::Provenance>,
}
fn residue(x: &BigInt, p: &BigUint) -> BigUint {
    let p = BigInt::from(p.clone());
    ((x % &p + &p) % p).to_biguint().unwrap()
}
fn generator(polynomial: &super::polynomial::Certificate, order: &BigUint) -> Result<[String; 2]> {
    let group = Supersingular::new(
        CurveId::from_str(polynomial.curve()).ok_or("unknown logarithm curve")?,
    )?;
    let fields = polynomial.polynomials()?;
    let g = &fields[1];
    let alpha = polynomial.pairing_root()?;
    if &group.p % 8u32 != BigUint::from(3u32)
        || &group.p + 1u32 != &group.n * 4u32
        || &group.n != order
        || g[0] != -&g[2]
    {
        return Err("unsupported Frobenius logarithm normalization parameters".into());
    }
    let minus_one = Fp2 {
        re: &group.p - 1u32,
        im: BigUint::zero(),
    };
    let cube = alpha.pow(&3u32.into(), &group.p);
    let frobenius = alpha.pow(&group.p, &group.p);
    if alpha.pow(&4u32.into(), &group.p) != minus_one || cube != frobenius {
        return Err("quartic automorphism does not realize the required field Frobenius".into());
    }
    let inverse_v = residue(&g[2], &group.p)
        .modinv(&group.p)
        .ok_or("noninvertible finite-field leading coefficient")?;
    let trace = (BigUint::zero() + &group.p - residue(&g[1], &group.p)) * inverse_v % &group.p;
    let conjugate = Fp2 {
        re: (&trace + &group.p - &alpha.re) % &group.p,
        im: (&group.p - &alpha.im) % &group.p,
    };
    if conjugate != frobenius {
        return Err("quadratic conjugation does not realize field Frobenius".into());
    }
    let epsilon = Fp2 {
        re: (BigUint::one() + &alpha.re + &group.p - &cube.re) % &group.p,
        im: (&alpha.im + &group.p - &cube.im) % &group.p,
    };
    if epsilon.pow(&(&group.p + 1u32), &group.p) != minus_one {
        return Err("quartic normalization unit has the wrong relative norm".into());
    }
    let generator = epsilon.pow(&8u32.into(), &group.p);
    if generator == Fp2::one() || generator.pow(&group.n, &group.p) != Fp2::one() {
        return Err("quartic unit does not provide a nontrivial subgroup generator".into());
    }
    Ok([generator.re.to_str_radix(16), generator.im.to_str_radix(16)])
}
fn power(mut a: u64, mut n: u64, q: u64) -> u64 {
    let mut out = 1;
    while n != 0 {
        if n & 1 != 0 {
            out = (u128::from(out) * u128::from(a) % u128::from(q)) as u64;
        }
        a = (u128::from(a) * u128::from(a) % u128::from(q)) as u64;
        n >>= 1;
    }
    out
}
fn orbit(side: usize, prime: u64, root: u64) -> Result<(Column, i32)> {
    if prime < 3 || root == 0 || root >= prime {
        return Err("invalid ordinary logarithm ideal".into());
    }
    let conjugate = if side == 0 {
        power(root, 3, prime)
    } else {
        (prime - power(root, prime - 2, prime)) % prime
    };
    if conjugate == root {
        return Err("ordinary ideal unexpectedly fixed by Frobenius".into());
    }
    let representative = root.min(conjugate);
    Ok((
        Column::Ideal {
            side,
            prime,
            root: representative,
        },
        if root == representative { 1 } else { -1 },
    ))
}
fn construct(source: &Snapshot, proof: impl Into<units::Witness>) -> Result<(System, Context)> {
    construct_many(std::slice::from_ref(source), proof, false, None)
}
fn construct_many(
    sources: &[Snapshot],
    proof: impl Into<units::Witness>,
    multiple: bool,
    identity: Option<String>,
) -> Result<(System, Context)> {
    construct_many_inner(sources, proof.into(), multiple, identity, None)
}
fn construct_many_controlled(
    sources: &[Snapshot],
    proof: units::Witness,
    multiple: bool,
    identity: Option<String>,
    control: &crate::sieve::linear::Control,
) -> Result<(System, Context)> {
    construct_many_inner(sources, proof, multiple, identity, Some(control))
}
fn construct_many_inner(
    sources: &[Snapshot],
    proof: units::Witness,
    multiple: bool,
    identity: Option<String>,
    control: Option<&crate::sieve::linear::Control>,
) -> Result<(System, Context)> {
    let normalizer = if let Some(control) = control {
        control.check()?;
        equation::Normalizer::new_controlled(proof, control)?
    } else {
        equation::Normalizer::new(proof)?
    };
    let units = &normalizer.units;
    for source in sources {
        normalizer.check(&source.manifest)?;
    }
    let generator = normalizer.field_generator.clone();
    let mut names = BTreeSet::from([Column::QuadraticUnit {}]);
    for row in sources.iter().flat_map(|s| &s.rows) {
        if let Some(control) = control {
            control.check()?;
        }
        for (side, powers) in row.powers.iter().enumerate() {
            for p in powers {
                if let Some((column, _)) = normalizer.contribution(side, p, row)? {
                    names.insert(column);
                }
            }
        }
    }
    let columns: Vec<_> = names.into_iter().collect();
    if columns.len() > super::MAX_LOG_COLUMNS {
        return Err("logarithm column count exceeds the native linear-system limit".into());
    }
    let indices: BTreeMap<_, _> = columns
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, c)| (c, i))
        .collect();
    let mut equations = BTreeSet::new();
    let (mut rows, mut rhs) = (Vec::new(), Vec::new());
    let (mut zero_rows, mut duplicate_rows) = (0, 0);
    let mut equation_sources = Vec::new();
    for (source_index, source) in sources.iter().enumerate() {
        for (row_index, relation) in source.rows.iter().enumerate() {
            if let Some(control) = control {
                control.check()?;
            }
            let Some(key) = normalizer.equation(relation)? else {
                zero_rows += 1;
                continue;
            };
            let normalized: Vec<_> = key
                .terms
                .into_iter()
                .map(|(c, v)| (indices[&c], v))
                .collect();
            let right = key.right;
            if !equations.insert((normalized.clone(), right.clone())) {
                duplicate_rows += 1;
                continue;
            }
            rows.push(
                normalized
                    .into_iter()
                    .map(|(c, v)| (c, Coefficient::Residue(v)))
                    .collect(),
            );
            rhs.push(right);
            equation_sources.push(sources::RowRef {
                source: source_index,
                row: row_index,
            });
        }
    }
    if rows.is_empty() {
        return Err("no nontrivial logarithm equations remain".into());
    }
    let system = System {
        schema: MODULAR_SYSTEM.into(),
        curve: units.proof.polynomial().curve().into(),
        columns: columns.len(),
        rows,
        rhs: Some(rhs),
    };
    system.validate()?;
    let context = Context {
        schema: if multiple { MULTI_SCHEMA } else { SCHEMA }.into(),
        method: if sources
            .iter()
            .any(|s| s.manifest.has_quadratic_exceptions())
        {
            EXCEPTIONAL_METHOD
        } else {
            METHOD
        }
        .into(),
        source_sha256: match identity {
            Some(identity) => identity,
            None => sources::digest(sources, multiple)?,
        },
        system_sha256: system.digest()?,
        unit_maps: units.proof.clone(),
        field_generator: generator,
        columns,
        source_rows: sources.iter().map(|s| s.rows.len()).sum(),
        zero_rows,
        duplicate_rows,
        full_field_logs_certified: false,
        aggregation: if multiple {
            Some(sources::Provenance {
                source_sha256: sources
                    .iter()
                    .map(Snapshot::digest)
                    .collect::<Result<_>>()?,
                equation_sources,
            })
        } else {
            None
        },
    };
    Ok((system, context))
}
fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    if serde_json::to_vec_pretty(value)?.len() as u64 + 1 > super::MAX_LOG_BYTES {
        return Err("logarithm artifact exceeds 256 MiB".into());
    }
    crate::save_new(path, value)
}
fn status(system: &System, context: &Context) -> serde_json::Value {
    serde_json::json!({"curve":system.curve,"source_rows":context.source_rows,"equations":system.rows.len(),"columns":system.columns,"duplicate_rows":context.duplicate_rows,"zero_rows":context.zero_rows,"full_field_logs_certified":false,"complete_nfs":false})
}
pub(super) struct SourceOptions {
    pub compact: bool,
    pub coalesce: bool,
}
pub(super) fn build(
    relations: &[std::path::PathBuf],
    snapshots: &[std::path::PathBuf],
    unit_maps: &Path,
    directory: &Path,
    options: SourceOptions,
    prune: bool,
    core_bound: Option<u32>,
) -> Result<()> {
    if directory.try_exists()? {
        return Err("logarithm output directory already exists; refusing overwrite".into());
    }
    let proof: units::Witness = super::read(unit_maps)?;
    let (source, coalescing) =
        sources::Data::from_inputs(relations, snapshots, options.compact, options.coalesce)?;
    let (source, mut pruning) = if prune {
        let (s, stats) = core::select(source, proof.clone(), core_bound)?;
        (s, Some(stats))
    } else {
        (source, None)
    };
    let (system, context) = source.construct(proof)?;
    if let Some(stats) = &mut pruning {
        stats.retained_columns = system.columns;
    }

    publish(&source, &system, &context, directory)?;
    let mut result = status(&system, &context);
    if let Some(stats) = coalescing {
        result["coalescing"] = serde_json::to_value(stats)?;
    }
    if let Some(stats) = pruning {
        result["pruning"] = serde_json::to_value(stats)?;
    }
    println!("{}", result);
    Ok(())
}
fn publish(
    source: &sources::Data,
    system: &System,
    context: &Context,
    directory: &Path,
) -> Result<()> {
    if let Some(parent) = directory.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(directory)?;
    source.save(&directory.join("source.json"))?;
    save(&directory.join("system.json"), system)?;
    // Publish the context last. A partial folder is never a verified bundle.
    save(&directory.join("log-context.json"), context)?;
    Ok(())
}
pub(super) fn verify_file(directory: &Path) -> Result<()> {
    let (_, system, context) = load_verified(directory)?;
    println!("{}", status(&system, &context));
    Ok(())
}
fn load_verified(directory: &Path) -> Result<(sources::Data, System, Context)> {
    load_verified_inner(directory, None)
}
fn load_verified_controlled(
    directory: &Path,
    control: &crate::sieve::linear::Control,
) -> Result<(sources::Data, System, Context)> {
    load_verified_inner(directory, Some(control))
}
fn load_verified_inner(
    directory: &Path,
    control: Option<&crate::sieve::linear::Control>,
) -> Result<(sources::Data, System, Context)> {
    let profile = std::env::var_os("ECDLP_PROFILE_FIELD_LOG_REPLAY").is_some();
    let mut stage = std::time::Instant::now();
    if let Some(control) = control {
        control.check()?;
    }
    let source: sources::Data = super::read_log(&directory.join("source.json"))?;
    if profile {
        eprintln!(
            "Field-log replay read source: {} ms",
            stage.elapsed().as_millis()
        );
        stage = std::time::Instant::now();
    }
    if let Some(control) = control {
        source.verify_controlled(control)?;
    } else {
        source.verify()?;
    }
    if profile {
        eprintln!(
            "Field-log replay verify source: {} ms",
            stage.elapsed().as_millis()
        );
        stage = std::time::Instant::now();
    }
    let system: System = super::read_log(&directory.join("system.json"))?;
    system.validate()?;
    let context: Context = super::read_log(&directory.join("log-context.json"))?;
    if profile {
        eprintln!(
            "Field-log replay read equations: {} ms",
            stage.elapsed().as_millis()
        );
        stage = std::time::Instant::now();
    }
    let (expected, metadata) = if let Some(control) = control {
        source.construct_controlled(context.unit_maps.clone(), control)?
    } else {
        source.construct(context.unit_maps.clone())?
    };
    if profile {
        eprintln!(
            "Field-log replay reconstruct equations: {} ms",
            stage.elapsed().as_millis()
        );
        stage = std::time::Instant::now();
    }
    if system.digest()? != expected.digest()?
        || serde_json::to_value(&context)? != serde_json::to_value(&metadata)?
    {
        return Err("logarithm equation, normalization, source or column metadata mismatch".into());
    }
    if let Some(control) = control {
        control.check()?;
    }
    if profile {
        eprintln!(
            "Field-log replay compare equations: {} ms",
            stage.elapsed().as_millis()
        );
    }
    Ok((source, system, context))
}
#[cfg(test)]
mod tests;
