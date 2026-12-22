//! Primitive linear-element relations, including the nonmonic denominator.
//! Ordinary smooth rows are a subset, not a complete NFS logarithm system.
pub(super) mod batch;
mod buckets;
pub(super) mod coalesce;
pub(super) mod descent;
pub(in crate::sieve) mod exceptional;
mod journal;
mod lattice;
mod norms;
pub(super) mod reader;
mod reciprocal;
mod sampling;
mod storage;
use norms::{Huge, Norm, Wide};
mod secondary;
use super::{
    cofactor::{self, BatchResult},
    factor_base::FactorBase,
    polynomial,
    schirokauer::Evaluator,
};
use crate::{runtime, Result};
use ecdlp_core::curves::CurveId;
use num_bigint::{BigInt, BigUint};
use num_traits::{One, ToPrimitive, Zero};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::{OnceCell, RefCell},
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const SCHEMA: &str = "ecdlp-participant/sieve-relations/v1";
const METHOD: &str = "primitive-ordinary-smooth-phi8-quadratic/v1";
const LARGE_METHOD: &str = "primitive-large-prime-phi8-quadratic/v1";
const QUADRATIC_METHOD: &str = "primitive-ordinary-smooth-quadratic-unit/v1";
const QUADRATIC_LARGE_METHOD: &str = "primitive-large-prime-quadratic-unit/v1";
const LATTICE_METHOD: &str = "primitive-special-q-smooth-phi8-quadratic/v1";
const LATTICE_LARGE_METHOD: &str = "primitive-special-q-large-prime-phi8-quadratic/v1";
const QUADRATIC_LATTICE_METHOD: &str = "primitive-special-q-smooth-quadratic-unit/v1";
const QUADRATIC_LATTICE_LARGE_METHOD: &str = "primitive-special-q-large-prime-quadratic-unit/v1";
const BLOCK: usize = 4096;
const FRAME_ROWS: usize = 128;

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub(crate) enum FirstSide {
    Quartic,
    Quadratic,
}
impl FirstSide {
    fn index(self) -> usize {
        match self {
            Self::Quartic => 0,
            Self::Quadratic => 1,
        }
    }
}

pub(super) struct Args {
    pub directory: PathBuf,
    pub factor_base: Option<PathBuf>,
    pub quadratic_only: bool,
    pub quadratic_root: bool,
    pub quadratic_exceptions: bool,
    pub sieve_first: Option<FirstSide>,
    pub special_q: Option<u64>,
    pub special_q_root: Option<u64>,
    pub special_q_side: Option<FirstSide>,
    pub radius: Option<u32>,
    pub b_min: Option<u32>,
    pub b_max: Option<u32>,
    pub large_primes: Option<u32>,
    pub large_prime_bound: Option<u64>,
    pub cofactor_work: Option<u64>,
    pub seconds: u64,
    pub rows: u64,
    pub max_bytes: u64,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Denominator {
    // theta = v*alpha; J=(v, theta+u), Norm(J)=v.
    norm: String,
    theta_polynomial: [String; 3],
    theta_shift: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest<B = Arc<FactorBase>> {
    schema: String,
    method: String,
    factor_base: B,
    radius: u32,
    b_max: u32,
    quadratic_denominator: Denominator,
    // Omitted for legacy fully-smooth manifests, preserving their exact identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    large_primes: Option<LargePrimePlan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    special_q: Option<lattice::Plan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cofactor_seed: Option<CofactorSeed>,
    #[serde(default, skip_serializing_if = "is_false")]
    quadratic_root: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quadratic_exceptions: Option<exceptional::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    b_min: Option<u32>,
}
fn is_false(value: &bool) -> bool {
    !*value
}
#[derive(Clone, Copy, Serialize, Deserialize)]
enum CofactorSeed {
    #[serde(rename = "norm-v1")]
    NormV1,
}
impl<B> Manifest<B> {
    fn bind_base<C>(self, factor_base: C) -> Manifest<C> {
        Manifest {
            schema: self.schema,
            method: self.method,
            factor_base,
            radius: self.radius,
            b_max: self.b_max,
            quadratic_denominator: self.quadratic_denominator,
            large_primes: self.large_primes,
            special_q: self.special_q,
            cofactor_seed: self.cofactor_seed,
            quadratic_root: self.quadratic_root,
            quadratic_exceptions: self.quadratic_exceptions,
            b_min: self.b_min,
        }
    }
}
impl Manifest<usize> {
    pub(super) fn resolve(self, bases: &[Arc<FactorBase>]) -> Result<Manifest> {
        let base = bases
            .get(self.factor_base)
            .ok_or("shared source factor-base index is out of range")?
            .clone();
        Ok(self.bind_base(base))
    }
}
impl Manifest {
    pub(super) fn base(&self) -> &Arc<FactorBase> {
        &self.factor_base
    }
    pub(super) fn reference(&self, index: usize) -> Manifest<usize> {
        self.clone().bind_base(index)
    }
    pub(super) fn rebind(&mut self, base: Arc<FactorBase>) {
        self.factor_base = base;
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LargePrimePlan {
    bound: u64,
    max_per_side: u32,
    cofactor_work: u64,
}
impl Manifest {
    pub(in crate::sieve) fn has_quadratic_exceptions(&self) -> bool {
        self.quadratic_exceptions.is_some()
    }
    fn quadratic_only(&self) -> bool {
        matches!(
            self.method.as_str(),
            QUADRATIC_METHOD
                | QUADRATIC_LARGE_METHOD
                | QUADRATIC_LATTICE_METHOD
                | QUADRATIC_LATTICE_LARGE_METHOD
        )
    }
    pub(super) fn require_two_sided(&self) -> Result<()> {
        if self.quadratic_only() {
            return Err(
                "quadratic-only relations certify unit classes, not two-sided logarithm equations"
                    .into(),
            );
        }
        Ok(())
    }
    pub(super) fn polynomial(&self) -> &polynomial::Certificate {
        self.factor_base.polynomial()
    }
    fn width(&self) -> u64 {
        2 * u64::from(self.radius) + 1
    }
    fn total(&self) -> u64 {
        self.b_max
            .checked_sub(self.first_b())
            .map_or(0, |span| self.width() * (u64::from(span) + 1))
    }
    fn first_b(&self) -> u32 {
        self.b_min.unwrap_or(1)
    }
    fn pair(&self, index: u64, sampling: &sampling::Plan) -> (i32, u32) {
        let (i, j) = self.coordinates(index);
        let i = i + sampling.shift(j);
        self.special_q
            .as_ref()
            .map_or((i, j), |plan| plan.pair(i, j))
    }
    fn coordinates(&self, index: u64) -> (i32, u32) {
        (
            (index % self.width()) as i32 - self.radius as i32,
            (index / self.width() + u64::from(self.first_b())) as u32,
        )
    }
    fn digest(&self) -> Result<[u8; 32]> {
        Ok(Sha256::digest(serde_json::to_vec(self)?).into())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Power {
    pub prime: u64,
    pub root: u64,
    pub exponent: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    pub index: u64,
    pub a: i32,
    pub b: u32,
    forms: [String; 2],
    pub powers: [Vec<Power>; 2],
    // pi=1-zeta_8, Norm(pi)=2, (2)=(pi)^4. Never an ordinary root.
    quartic_two_exponent: u32,
    quadratic_denominator_exponent: i32,
    pub full_maps: [Vec<String>; 2],
}
impl Row {
    pub(super) fn coefficients(&self) -> [BigInt; 2] {
        [self.a.into(), self.b.into()]
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    pub manifest: Manifest,
    pub rows: Vec<Row>,
}
impl Snapshot {
    fn bounds(&self) -> Result<()> {
        if self.rows.is_empty()
            || self.rows.len() > super::MAX_RELATION_ROWS
            || self
                .rows
                .iter()
                .map(|r| r.powers.iter().map(Vec::len).sum::<usize>() + 2)
                .sum::<usize>()
                > super::MAX_RELATION_TERMS
        {
            return Err("logarithm snapshot exceeds the bounded row or supplied-term limit".into());
        }
        Ok(())
    }
    pub(super) fn verify(&self) -> Result<()> {
        self.bounds()?;
        let ctx = Context::new(&self.manifest)?;
        self.verify_rows(&ctx)
    }
    pub(super) fn verify_controlled(&self, control: &super::linear::Control) -> Result<()> {
        control.check()?;
        self.bounds()?;
        let ctx = Context::new(&self.manifest)?;
        self.verify_rows_controlled(&ctx, control)
    }
    fn verify_rows_controlled(
        &self,
        ctx: &Context,
        control: &super::linear::Control,
    ) -> Result<()> {
        control.check()?;
        // Ordering is a source-wide invariant, including task boundaries.
        for (index, pair) in self.rows.windows(2).enumerate() {
            if index % 1024 == 0 {
                control.check()?;
            }
            if pair[0].index >= pair[1].index {
                return Err("duplicate or unordered snapshot rows".into());
            }
        }
        let workers = control.thread_limit().min(self.rows.len().div_ceil(64));
        if workers <= 1 {
            for row in &self.rows {
                control.check()?;
                ctx.verify(&self.manifest, row)?;
            }
            return control.check();
        }
        let chunk = self.rows.len().div_ceil(workers);
        let count = self.rows.len().div_ceil(chunk);
        let seed = ctx.replay_seed();
        control.run_workers(count, |worker| {
            // Rc/RefCell caches are constructed and remain inside this task.
            let local = seed.context().map_err(|e| e.to_string())?;
            for row in &self.rows[worker * chunk..((worker + 1) * chunk).min(self.rows.len())] {
                control.check().map_err(|e| e.to_string())?;
                local
                    .verify(&self.manifest, row)
                    .map_err(|e| format!("relation row {}: {e}", row.index))?;
            }
            Ok(())
        })
    }
    fn verify_rows(&self, ctx: &Context) -> Result<()> {
        let mut previous = None;
        for row in &self.rows {
            if previous.is_some_and(|n| n >= row.index) {
                return Err("duplicate or unordered snapshot rows".into());
            }
            ctx.verify(&self.manifest, row)?;
            previous = Some(row.index);
        }
        Ok(())
    }
    pub(super) fn digest(&self) -> Result<String> {
        json_digest(self)
    }
}
/// A checked immutable base; pointer equality prevents using this proof for a
/// different value, including a clone modified through Arc::make_mut.
pub(super) struct VerifiedBase(Arc<FactorBase>);
impl VerifiedBase {
    pub(super) fn new(base: Arc<FactorBase>) -> Result<Self> {
        base.verify()?;
        Ok(Self(base))
    }
    pub(super) fn verify(&self, source: &Snapshot) -> Result<()> {
        let ctx = self.context(&source.manifest)?;
        source.bounds()?;
        source.verify_rows(&ctx)
    }
    pub(super) fn verify_controlled(
        &self,
        source: &Snapshot,
        control: &super::linear::Control,
    ) -> Result<()> {
        control.check()?;
        let ctx = self.context(&source.manifest)?;
        source.bounds()?;
        source.verify_rows_controlled(&ctx, control)
    }
    fn context(&self, manifest: &Manifest) -> Result<Context> {
        if !Arc::ptr_eq(&self.0, manifest.base()) {
            return Err("shared factor-base verification identity mismatch".into());
        }
        Context::new_inner(manifest, false)
    }
}
pub(super) fn json_digest(value: &impl Serialize) -> Result<String> {
    use std::io::{BufWriter, Write};
    struct Hash<'a>(&'a mut Sha256);
    impl Write for Hash<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut hash = Sha256::new();
    {
        let mut writer = BufWriter::with_capacity(65536, Hash(&mut hash));
        serde_json::to_writer(&mut writer, value)?;
        writer.flush()?;
    }
    Ok(hex::encode(hash.finalize()))
}
pub(super) fn snapshot(directory: &Path) -> Result<Snapshot> {
    let _lock = runtime::JobLock::acquire(&directory.join("collection.lock"))?;
    let manifest = load(directory)?;
    let ctx = Context::new(&manifest)?;
    let path = directory.join("relations.bin");
    if fs::metadata(&path)?.len() > super::MAX_BYTES {
        return Err("logarithm snapshot journal exceeds 64 MiB".into());
    }
    let mut rows = Vec::new();
    let mut terms = 0;
    let _journal = journal::Log::visit(&path, &manifest, &ctx, false, &mut |row| {
        terms += row.powers.iter().map(Vec::len).sum::<usize>() + 2;
        if rows.len() == super::MAX_RELATION_ROWS || terms > super::MAX_RELATION_TERMS {
            return Err("logarithm snapshot dimensions exceed the linear-system limits".into());
        }
        rows.push(row.clone());
        Ok(())
    })?;
    let snapshot = Snapshot { manifest, rows };
    snapshot.bounds()?;
    Ok(snapshot)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
fn subgroup_order(base: &FactorBase) -> Result<BigUint> {
    Ok(crate::general::Group::for_curve(
        CurveId::from_str(base.polynomial().curve()).ok_or("unknown relation curve")?,
    )
    .order())
}
fn denominator(g: &[BigInt]) -> Denominator {
    Denominator {
        norm: g[2].to_string(),
        theta_polynomial: [(&g[0] * &g[2]).to_string(), g[1].to_string(), "1".into()],
        theta_shift: g[1].to_string(),
    }
}
struct Context {
    quadratic_only: bool,
    exceptions: Option<exceptional::Rules>,
    exceptional_primes: Vec<(u32, u64)>,
    secondary: Option<(usize, secondary::ProductTree)>,
    lattice: Option<lattice::Plan>,
    sieve: OnceCell<SieveCache>,
    grid: (u32, u32),
    sampling: sampling::Plan,
    forced_special: bool,
    survivor_cap: u128,
    large_plan: Option<(u64, u32)>,
    fields: [Vec<BigInt>; 2],
    model: norms::Model,
    entries: Arc<[Vec<(u32, u32)>; 2]>,
    ideals: Arc<[BTreeSet<(u64, u64)>; 2]>,
    prime_cache: RefCell<BTreeSet<u64>>,
    maps: Arc<Evaluator>,
}
// Only immutable, Sync components cross the worker boundary. The original
// collector context has lazy sieve tables and non-Sync primality/rule caches.
struct ReplaySeed<'a> {
    quadratic_only: bool,
    exceptions: bool,
    exceptional_primes: &'a Vec<(u32, u64)>,
    lattice: &'a Option<lattice::Plan>,
    grid: (u32, u32),
    sampling: sampling::Plan,
    forced_special: bool,
    survivor_cap: u128,
    large_plan: Option<(u64, u32)>,
    fields: &'a [Vec<BigInt>; 2],
    model: &'a norms::Model,
    entries: &'a Arc<[Vec<(u32, u32)>; 2]>,
    ideals: &'a Arc<[BTreeSet<(u64, u64)>; 2]>,
    maps: &'a Arc<Evaluator>,
}
impl ReplaySeed<'_> {
    fn context(&self) -> Result<Context> {
        Ok(Context {
            quadratic_only: self.quadratic_only,
            exceptions: if self.exceptions {
                Some(exceptional::Rules::new(&self.fields[1])?)
            } else {
                None
            },
            exceptional_primes: self.exceptional_primes.clone(),
            secondary: None,
            lattice: self.lattice.clone(),
            sieve: OnceCell::new(),
            grid: self.grid,
            sampling: self.sampling,
            forced_special: self.forced_special,
            survivor_cap: self.survivor_cap,
            large_plan: self.large_plan,
            fields: self.fields.clone(),
            model: self.model.clone(),
            entries: self.entries.clone(),
            ideals: self.ideals.clone(),
            prime_cache: RefCell::new(BTreeSet::new()),
            maps: self.maps.clone(),
        })
    }
}
struct SieveCache {
    inverse: [Vec<u64>; 2],
    lattice: Option<lattice::SievePlan>,
}
impl Context {
    fn replay_seed(&self) -> ReplaySeed<'_> {
        ReplaySeed {
            quadratic_only: self.quadratic_only,
            exceptions: self.exceptions.is_some(),
            exceptional_primes: &self.exceptional_primes,
            lattice: &self.lattice,
            grid: self.grid,
            sampling: self.sampling,
            forced_special: self.forced_special,
            survivor_cap: self.survivor_cap,
            large_plan: self.large_plan,
            fields: &self.fields,
            model: &self.model,
            entries: &self.entries,
            ideals: &self.ideals,
            maps: &self.maps,
        }
    }
    fn sieve(&self) -> &SieveCache {
        self.sieve.get_or_init(|| {
            let inverse = self.entries.each_ref().map(|entries| {
                let (mut previous, mut inverse) = (0, 0);
                entries
                    .iter()
                    .map(|&(p, _)| {
                        if p != previous {
                            previous = p;
                            inverse = reciprocal::inverse(u64::from(p));
                        }
                        inverse
                    })
                    .collect()
            });
            let lattice = self.lattice.as_ref().map(|p| {
                let mut plan =
                    lattice::SievePlan::new_selected(p, &self.entries, self.quadratic_only);
                plan.enable_buckets(self.grid.0, self.grid.1);
                plan
            });
            SieveCache { inverse, lattice }
        })
    }
    fn new(job: &Manifest) -> Result<Self> {
        Self::new_inner(job, true)
    }
    fn new_inner(job: &Manifest, verify_base: bool) -> Result<Self> {
        if job.schema != SCHEMA
            || job.method
                != match (
                    job.quadratic_only(),
                    job.large_primes.is_some(),
                    job.special_q.is_some(),
                ) {
                    (false, false, false) => METHOD,
                    (false, true, false) => LARGE_METHOD,
                    (true, false, false) => QUADRATIC_METHOD,
                    (true, true, false) => QUADRATIC_LARGE_METHOD,
                    (false, false, true) => LATTICE_METHOD,
                    (false, true, true) => LATTICE_LARGE_METHOD,
                    (true, false, true) => QUADRATIC_LATTICE_METHOD,
                    (true, true, true) => QUADRATIC_LATTICE_LARGE_METHOD,
                }
            || !(1..=1_000_000).contains(&job.radius)
            || !(1..=1_000_000).contains(&job.b_max)
            || !(1..=job.b_max).contains(&job.first_b())
        {
            return Err("invalid relation schema, method or grid bounds".into());
        }
        if verify_base {
            job.factor_base.verify()?;
        }
        let fields = job.factor_base.polynomial().polynomials()?;
        if fields[0] != [1.into(), 0.into(), 0.into(), 0.into(), 1.into()] || fields[1].len() != 3 {
            return Err("relation collector requires Phi8 and a quadratic".into());
        }
        let g = &fields[1];
        let model = norms::Model::new(g)?;
        let sampling = sampling::Plan::new(job, &model)?;
        if job.quadratic_denominator != denominator(g) {
            return Err("unproved quadratic denominator ideal".into());
        }
        let order = subgroup_order(&job.factor_base)?;
        if order <= job.factor_base.bound().into() {
            return Err("factor-base primes must be below the subgroup order".into());
        }
        if let Some(plan) = &job.large_primes {
            if !(1..=3).contains(&plan.max_per_side)
                || plan.bound <= u64::from(job.factor_base.bound())
                || plan.bound > 1_000_000_000_000
                || BigUint::from(plan.bound) >= order
                || !(1..=1_000_000_000).contains(&plan.cofactor_work)
            {
                return Err("invalid large-prime bounds, count or cofactor work".into());
            }
        }
        if job.cofactor_seed.is_some() && job.large_primes.is_none() {
            return Err("cofactor seed rule requires a large-prime plan".into());
        }
        let entries = [job.factor_base.entries(0), job.factor_base.entries(1)];
        if let Some(plan) = &job.special_q {
            plan.verify(job, &entries)?;
        }
        let lattice = job.special_q.clone();
        let ideals = entries.each_ref().map(|side| {
            side.iter()
                .map(|&(q, r)| (u64::from(q), u64::from(r)))
                .collect::<BTreeSet<_>>()
        });
        let maps = Evaluator::new(job.factor_base.polynomial())?;
        let ctx = Self {
            quadratic_only: job.quadratic_only(),
            exceptions: if job.has_quadratic_exceptions() {
                Some(exceptional::Rules::new(&fields[1])?)
            } else {
                None
            },
            exceptional_primes: if job.has_quadratic_exceptions() {
                job.factor_base
                    .exceptional_primes(1)
                    .into_iter()
                    .map(|p| (p, reciprocal::inverse(u64::from(p))))
                    .collect()
            } else {
                Vec::new()
            },
            secondary: None,
            lattice,
            sieve: OnceCell::new(),
            grid: (job.radius, job.b_max),
            sampling,
            forced_special: job
                .special_q
                .as_ref()
                .is_some_and(|p| p.prime > u64::from(job.factor_base.bound())),
            large_plan: job.large_primes.as_ref().map(|p| (p.bound, p.max_per_side)),
            survivor_cap: job
                .large_primes
                .as_ref()
                .map_or(1, |p| u128::from(p.bound).pow(p.max_per_side)),
            fields,
            model,
            entries: Arc::new(entries),
            ideals: Arc::new(ideals),
            prime_cache: RefCell::new(BTreeSet::new()),
            maps: Arc::new(maps),
        };
        if let Some(plan) = &job.special_q {
            if ctx.forced_special && !ctx.large_ideal(plan.side, plan.prime, plan.root) {
                return Err("large special-q must be a proved prime with an ordinary simple polynomial root".into());
            }
        }
        Ok(ctx)
    }
    fn pair(&self, job: &Manifest, index: u64) -> (i32, u32) {
        job.pair(index, &self.sampling)
    }
    fn residual_cap<N: Norm>(&self, sieve: &Sieve<N>, cell: usize) -> u128 {
        let count = sieve.forced_count(cell);
        if count == 0 {
            return self.survivor_cap;
        }
        match self.large_plan {
            Some((bound, max)) if count <= max => u128::from(bound).pow(max - count),
            _ => 0,
        }
    }
    fn admissible(&self, a: i32, b: u32) -> bool {
        b != 0
            && gcd(u128::from(a.unsigned_abs()), u128::from(b)) == 1
            && (self.exceptions.is_some()
                || gcd(u128::from(b), u128::from(self.model.v_mod(u64::from(b)))) == 1)
    }
    fn vectors(&self, a: i32, b: u32) -> Result<[Vec<String>; 2]> {
        if self.quadratic_only {
            Ok([Vec::new(), self.maps.side_vector(1, &[a.into(), b.into()])?])
        } else {
            self.maps.vectors(a, b)
        }
    }
    #[cfg(test)]
    fn forms(&self, a: i32, b: u32) -> [i128; 2] {
        let f = self.model.small.expect("narrow test model");
        let (a, b) = (i128::from(a), i128::from(b));
        [
            a.pow(4) + b.pow(4),
            f.v * a * a - f.u * a * b + f.c * f.v * b * b,
        ]
    }
    fn ordinary_norm<N: Norm>(&self, n: N) -> bool {
        if self.exceptions.is_some() {
            return true;
        }
        if let (Some(d), Some(n)) = (self.model.small.and_then(|f| f.discriminant), n.to_u128()) {
            return gcd(n, self.model.v.to_u128().unwrap()) == 1 && gcd(n, d) == 1;
        }
        let n = n.big();
        [&self.model.v, &self.model.discriminant]
            .into_iter()
            .all(|d| {
                let (mut a, mut b) = (n.clone(), d.clone());
                while !b.is_zero() {
                    let r = &a % &b;
                    a = b;
                    b = r;
                }
                a.is_one()
            })
    }
    fn prime(&self, q: u64) -> bool {
        if self.prime_cache.borrow().contains(&q) {
            return true;
        }
        if !cofactor::prime64_reference(&BigUint::from(q)) {
            return false;
        }
        let mut cache = self.prime_cache.borrow_mut();
        if cache.len() >= 65536 {
            cache.pop_first();
        }
        cache.insert(q);
        true
    }
    fn large_ideal(&self, side: usize, q: u64, r: u64) -> bool {
        if r >= q || !self.prime(q) {
            return false;
        }
        let q_word = q;
        let (q, r) = (u128::from(q), u128::from(r));
        if side == 0 {
            let square = r * r % q;
            (square * square + 1) % q == 0 && (4 * square * r) % q != 0
        } else {
            let v = u128::from(self.model.v_mod(q_word));
            let unsigned_u = u128::from(self.model.u_mod(q_word));
            let u = if self.model.negative_u {
                (q - unsigned_u) % q
            } else {
                unsigned_u
            };
            let c = if self.model.c < 0 { (q - v) % q } else { v };
            v != 0
                && (&self.model.discriminant % BigUint::from(q)) != BigUint::zero()
                && ((v * r + u) % q * r + c).is_multiple_of(q)
                && !(2 * v * r + u).is_multiple_of(q)
        }
    }
    fn verify(&self, job: &Manifest, row: &Row) -> Result<()> {
        if self.quadratic_only != job.quadratic_only()
            || row.index >= job.total()
            || self.pair(job, row.index) != (row.a, row.b)
            || !self.admissible(row.a, row.b)
            || row.quadratic_denominator_exponent != -1
        {
            return Err(
                "invalid relation grid position, primitive pair or denominator exponent".into(),
            );
        }
        let input = [BigInt::from(row.a), BigInt::from(row.b)];
        let mut forms = Vec::new();
        for field in &self.fields {
            forms.push(polynomial::resultant(field, &input)?);
        }
        let ordinary = if self.model.bits() <= 192 {
            self.ordinary_norm(
                Wide::from_big(forms[1].magnitude()).ok_or("relation norm overflow")?,
            )
        } else {
            self.ordinary_norm(
                Huge::from_big(forms[1].magnitude()).ok_or("relation norm overflow")?,
            )
        };
        if row.forms != [forms[0].to_string(), forms[1].to_string()]
            || forms.iter().any(Zero::is_zero)
            || !ordinary
        {
            return Err("relation resultant or exceptional-prime exclusion mismatch".into());
        }
        let two = u32::from(row.a & 1 != 0 && row.b & 1 != 0);
        if row.quartic_two_exponent != two {
            return Err("incorrect ramified-two valuation".into());
        }
        for (side, norm) in forms.iter().enumerate() {
            if self.quadratic_only && side == 0 {
                if !row.powers[0].is_empty() {
                    return Err("quadratic-only row supplies uncertified quartic factors".into());
                }
                continue;
            }
            let mut product = if side == 0 {
                BigInt::from(1u32 << two)
            } else {
                BigInt::one()
            };
            let mut previous = 0;
            let mut large_count = 0;
            if row.powers[side].len() > self.model.bits() as usize {
                return Err("too many factors in relation".into());
            }
            for power in &row.powers[side] {
                if power.prime <= previous
                    || !(1..=self.model.bits() as u32).contains(&power.exponent)
                {
                    return Err("invalid ideal order or exponent".into());
                }
                let exceptional = if side == 1 {
                    match &self.exceptions {
                        Some(rules) => rules.rule(power.prime)?,
                        None => None,
                    }
                } else {
                    None
                };
                if let Some(rule) = &exceptional {
                    if rule.contribution(row.a, row.b, power.exponent)?.0 != power.root {
                        return Err("incorrect quadratic exceptional branch tag".into());
                    }
                } else if (i128::from(row.a) + i128::from(row.b) * i128::from(power.root))
                    .rem_euclid(i128::from(power.prime))
                    != 0
                {
                    return Err("incorrect ordinary ideal root".into());
                }
                if power.prime <= u64::from(job.factor_base.bound()) {
                    if exceptional.is_none()
                        && !self.ideals[side].contains(&(power.prime, power.root))
                    {
                        return Err("unrecognized small ordinary ideal".into());
                    }
                } else {
                    let plan = job
                        .large_primes
                        .as_ref()
                        .ok_or("unexpected large prime in smooth relation")?;
                    large_count += power.exponent;
                    if power.prime > plan.bound
                        || large_count > plan.max_per_side
                        || (exceptional.is_none()
                            && !self.large_ideal(side, power.prime, power.root))
                    {
                        return Err("invalid large prime, root, multiplicity or bound".into());
                    }
                }
                previous = power.prime;
                product *= BigInt::from(power.prime).pow(power.exponent);
                if product.bits() > self.model.bits() {
                    return Err("relation factor product exceeds norm bound".into());
                }
            }
            if product.magnitude() != norm.magnitude() {
                return Err("incomplete relation factorization".into());
            }
        }
        if row.full_maps != self.vectors(row.a, row.b)? {
            return Err("relation Schirokauer vector mismatch".into());
        }
        Ok(())
    }
}

struct Hit {
    next: u32,
    // Sieved primes/roots are <=10^6. Keep the dense hit arena at 16 bytes
    // even though accepted large-prime records need 64-bit values.
    prime: u32,
    root: u32,
    exponent: u32,
}
struct Sieve<N = u128> {
    remaining: Vec<N>,
    heads: Vec<u32>,
    hits: Vec<Hit>,
    special: Option<(u64, u64, Vec<u32>)>,
}
impl<N: Norm> Sieve<N> {
    fn new(remaining: Vec<N>) -> Self {
        Self {
            heads: vec![u32::MAX; remaining.len()],
            remaining,
            hits: Vec::new(),
            special: None,
        }
    }
    fn strip_special(&mut self, prime: u64, root: u64) -> Result<()> {
        let mut exponents = Vec::with_capacity(self.remaining.len());
        let inverse = reciprocal::inverse(prime);
        for n in &mut self.remaining {
            let mut exponent = 0;
            if *n != N::from_u128(0) {
                exponent = n.strip_cached(prime, inverse);
                if exponent == 0 {
                    return Err("validated special-q does not divide an active norm".into());
                }
            }
            exponents.push(exponent);
        }
        self.special = Some((prime, root, exponents));
        Ok(())
    }
    fn forced_count(&self, cell: usize) -> u32 {
        self.special
            .as_ref()
            .map_or(0, |(_, _, exponents)| exponents[cell])
    }
    fn divide(&mut self, lo: i32, b: u32, entries: &[(u32, u32)], inverses: &[u64]) {
        for (entry, &(prime, root)) in entries.iter().enumerate() {
            if b.is_multiple_of(prime) {
                continue;
            }
            let q = i64::from(prime);
            let residue = (-(i64::from(b) * i64::from(root))).rem_euclid(q);
            let first = (residue - i64::from(lo).rem_euclid(q)).rem_euclid(q) as usize;
            for cell in (first..self.remaining.len()).step_by(prime as usize) {
                let n = &mut self.remaining[cell];
                let exponent = n.strip_cached(u64::from(prime), inverses[entry]);
                if exponent == 0 {
                    continue;
                }
                let next = self.heads[cell];
                self.heads[cell] = self.hits.len() as u32;
                self.hits.push(Hit {
                    next,
                    prime,
                    root,
                    exponent,
                });
            }
        }
    }
    fn push(&mut self, cell: usize, prime: u32, root: u32, exponent: u32) {
        let next = self.heads[cell];
        self.heads[cell] = self.hits.len() as u32;
        self.hits.push(Hit {
            next,
            prime,
            root,
            exponent,
        });
    }
    fn powers(&self, cell: usize) -> Vec<Power> {
        let mut out = Vec::new();
        if let Some((prime, root, exponents)) = &self.special {
            if exponents[cell] != 0 {
                out.push(Power {
                    prime: *prime,
                    root: *root,
                    exponent: exponents[cell],
                });
            }
        }
        let mut hit = self.heads[cell];
        while hit != u32::MAX {
            let h = &self.hits[hit as usize];
            out.push(Power {
                prime: u64::from(h.prime),
                root: u64::from(h.root),
                exponent: h.exponent,
            });
            hit = h.next;
        }
        out.sort_unstable_by_key(|p| p.prime);
        out
    }
}
#[cfg(test)]
fn block(ctx: &Context, lo: i32, b: u32, len: usize) -> [Sieve; 2] {
    block_with::<u128>(ctx, &u128::prepare(&ctx.model), lo, b, len)
}
fn block_with<N: Norm>(
    ctx: &Context,
    form: &N::Form,
    lo: i32,
    b: u32,
    len: usize,
) -> [Sieve<N>; 2] {
    let mut values: [Vec<N>; 2] = std::array::from_fn(|_| Vec::with_capacity(len));
    let denominator_unit = ctx.exceptions.is_some()
        || gcd(u128::from(b), u128::from(ctx.model.v_mod(u64::from(b)))) == 1;
    for offset in 0..len {
        let a = lo + offset as i32;
        let forms = N::forms(form, a, b);
        // Exceptional quadratic primes are absent from this side's sieve, so
        // any such divisor survives in the remainder. Check again on acceptance.
        let active = denominator_unit && gcd(u128::from(a.unsigned_abs()), u128::from(b)) == 1;
        values[0].push(if active {
            if ctx.quadratic_only {
                N::from_u128(1)
            } else {
                forms[0].remove_two(a & 1 != 0 && b & 1 != 0)
            }
        } else {
            N::from_u128(0)
        });
        values[1].push(if active { forms[1] } else { N::from_u128(0) });
    }
    finish_sieves(
        ctx,
        values.map(Sieve::new),
        |cell| (lo + cell as i32, b),
        |sieve, side| sieve.divide(lo, b, &ctx.entries[side], &ctx.sieve().inverse[side]),
    )
}
fn finish_sieves<N: Norm>(
    ctx: &Context,
    mut sieves: [Sieve<N>; 2],
    pair: impl Fn(usize) -> (i32, u32),
    divide: impl Fn(&mut Sieve<N>, usize),
) -> [Sieve<N>; 2] {
    // Complete small exceptional powers must be removed BEFORE either side
    // applies a residual cofactor cap. Branch tags are computed only for survivors.
    for &(p, inverse) in &ctx.exceptional_primes {
        for cell in 0..sieves[1].remaining.len() {
            let n = &mut sieves[1].remaining[cell];
            if *n == N::from_u128(0) {
                continue;
            }
            let exponent = n.strip_cached(u64::from(p), inverse);
            if exponent != 0 {
                sieves[1].push(cell, p, 0, exponent);
            }
        }
    }
    if let Some((first, tree)) = &ctx.secondary {
        let (first, second) = (*first, 1 - *first);
        divide(&mut sieves[first], first);
        let survivors: Vec<_> = sieves[first]
            .remaining
            .iter()
            .enumerate()
            .filter_map(|(i, &n)| {
                (n != N::from_u128(0) && n <= N::from_u128(ctx.residual_cap(&sieves[first], i)))
                    .then_some(i)
            })
            .collect();
        // Exact root sieving wins on dense blocks. Bound product-tree queries
        // and use them only when the first side has removed almost every cell.
        if survivors.len() <= 64 {
            for cell in survivors {
                let (remaining, factors) = sieves[second].remaining[cell].secondary(tree);
                sieves[second].remaining[cell] = remaining;
                let (a, b) = pair(cell);
                for (prime, exponent) in factors {
                    let q = u64::from(prime);
                    let negative = (-i64::from(a)).rem_euclid(i64::from(prime)) as u64;
                    let inverse = power_mod(u64::from(b) % q, q - 2, q);
                    let root = (negative * inverse % q) as u32;
                    sieves[second].push(cell, prime, root, exponent);
                }
            }
            return sieves;
        }
        divide(&mut sieves[second], second);
        return sieves;
    }
    if !ctx.quadratic_only {
        divide(&mut sieves[0], 0);
    }
    divide(&mut sieves[1], 1);
    sieves
}
fn load(directory: &Path) -> Result<Manifest> {
    storage::load(directory, None)
}
fn power_mod(mut a: u64, mut n: u64, q: u64) -> u64 {
    let mut out = 1u64;
    while n != 0 {
        if n & 1 != 0 {
            out = (u128::from(out) * u128::from(a) % u128::from(q)) as u64;
        }
        a = (u128::from(a) * u128::from(a) % u128::from(q)) as u64;
        n >>= 1;
    }
    out
}
enum Candidate {
    Accepted([Vec<Power>; 2]),
    Rejected,
    Stopped,
}
struct Cofactoring<'a> {
    batch: &'a cofactor::Batch,
    deadline: Instant,
    stop: Arc<AtomicBool>,
}
fn cofactor_seed(rule: Option<CofactorSeed>, norm: u128, side: usize, index: u64) -> u64 {
    let input = match rule {
        None => index,
        // Noncryptographic mixing. Equal side/residual pairs must use exactly
        // the same bounded factor attempts, independently of grid orientation.
        Some(CofactorSeed::NormV1) => (norm as u64) ^ ((norm >> 64) as u64).rotate_left(29),
    };
    input
        .wrapping_mul(0x9e3779b97f4a7c15)
        .wrapping_add(42 + side as u64)
}
fn candidate<N: Norm>(
    ctx: &Context,
    job: &Manifest,
    sieves: &[Sieve<N>; 2],
    cell: usize,
    index: u64,
    cofactoring: Option<&Cofactoring<'_>>,
) -> Result<Candidate> {
    let residual = sieves.each_ref().map(|s| s.remaining[cell]);
    if residual
        .iter()
        .enumerate()
        .any(|(s, &n)| n == N::from_u128(0) || n > N::from_u128(ctx.residual_cap(&sieves[s], cell)))
    {
        return Ok(Candidate::Rejected);
    }
    let (a, b) = ctx.pair(job, index);
    // At most (10^12)^3 < 2^120, including multiplicity and forced-q powers.
    let residual = residual.map(|n| n.to_u128().expect("accepted cofactor cap is below 2^120"));
    if !ctx.ordinary_norm(N::forms(&N::prepare(&ctx.model), a, b)[1]) {
        return Ok(Candidate::Rejected);
    }
    let mut extras: [Vec<Power>; 2] = std::array::from_fn(|_| Vec::new());
    let order = if residual[0] >= residual[1] {
        [0, 1]
    } else {
        [1, 0]
    };
    for side in order {
        if residual[side] == 1 {
            continue;
        }
        let plan = job
            .large_primes
            .as_ref()
            .ok_or("large cofactor without plan")?;
        let worker = cofactoring.ok_or("large cofactor without shared engine")?;
        let seed = cofactor_seed(job.cofactor_seed, residual[side], side, index);
        let result = worker.batch.factor(
            residual[side],
            plan.cofactor_work,
            seed,
            worker.deadline,
            worker.stop.clone(),
        )?;
        if worker.stop.load(Ordering::Relaxed) || Instant::now() >= worker.deadline {
            return Ok(Candidate::Stopped);
        }
        let factors = match result {
            BatchResult::Complete(f) => f,
            BatchResult::Unresolved => return Ok(Candidate::Rejected),
            BatchResult::Stopped => return Ok(Candidate::Stopped),
        };
        let mut count = sieves[side].forced_count(cell);
        for (prime, exponent) in factors {
            count += exponent;
            if prime <= u64::from(job.factor_base.bound())
                || prime > plan.bound
                || count > plan.max_per_side
            {
                return Ok(Candidate::Rejected);
            }
            let exceptional = if side == 1 {
                match &ctx.exceptions {
                    Some(rules) => rules.rule(prime)?,
                    None => None,
                }
            } else {
                None
            };
            let root = if let Some(rule) = exceptional {
                rule.contribution(a, b, exponent)?.0
            } else {
                if u64::from(b) % prime == 0 {
                    return Ok(Candidate::Rejected);
                }
                let negative_a = (-i128::from(a)).rem_euclid(i128::from(prime)) as u64;
                let inverse = power_mod(u64::from(b) % prime, prime - 2, prime);
                (u128::from(negative_a) * u128::from(inverse) % u128::from(prime)) as u64
            };
            extras[side].push(Power {
                prime,
                root,
                exponent,
            });
        }
    }
    let mut powers = sieves.each_ref().map(|s| s.powers(cell));
    for (side, extra) in extras.into_iter().enumerate() {
        powers[side].extend(extra);
        powers[side].sort_unstable_by_key(|p| p.prime);
    }
    if let Some(rules) = &ctx.exceptions {
        for power in &mut powers[1] {
            if let Some(rule) = rules.rule(power.prime)? {
                power.root = rule.contribution(a, b, power.exponent)?.0;
            }
        }
    }
    Ok(Candidate::Accepted(powers))
}
fn status(job: &Manifest, state: &journal::State, reason: &str) -> serde_json::Value {
    serde_json::json!({"curve":job.factor_base.polynomial().curve(),"rows":state.rows,"next_index":state.cursor,"grid_points":job.total(),"grid_finished":state.cursor==job.total(),"journal_bytes":state.bytes,"stop_reason":reason,"quadratic_only":job.quadratic_only(),"special_q":job.special_q,"large_prime_bound":job.large_primes.as_ref().map(|p|p.bound),"large_primes_per_side":job.large_primes.as_ref().map_or(0,|p|p.max_per_side),"complete_nfs_logarithm_system":false})
}
fn new_manifest(args: &Args) -> Result<Manifest> {
    let factor_base = FactorBase::load(
        args.factor_base
            .as_deref()
            .ok_or("new collection requires --factor-base")?,
    )?;
    let fields = factor_base.polynomial().polynomials()?;
    let special_q = match (args.special_q_side, args.special_q, args.special_q_root) {
        (None, None, None) => None,
        (Some(side), Some(prime), Some(root)) => {
            Some(lattice::Plan::new(side.index(), prime, root)?)
        }
        _ => return Err("special-q requires a side, prime and root".into()),
    };
    let count = args.large_primes.unwrap_or(2);
    let large_primes = if count == 0 {
        if args.large_prime_bound.is_some() || args.cofactor_work.is_some() {
            return Err("large-prime options require --large-primes 1, 2 or 3".into());
        }
        None
    } else {
        let bound = args.large_prime_bound.unwrap_or(
            (u64::from(factor_base.bound()).pow(2))
                .min(1_000_000_000_000)
                .min(subgroup_order(&factor_base)?.to_u64().unwrap_or(u64::MAX) - 1),
        );
        Some(LargePrimePlan {
            bound,
            max_per_side: count,
            cofactor_work: args.cofactor_work.unwrap_or(100000),
        })
    };
    let job = Manifest {
        schema: SCHEMA.into(),
        method: match (
            args.quadratic_only,
            large_primes.is_some(),
            special_q.is_some(),
        ) {
            (false, false, false) => METHOD,
            (false, true, false) => LARGE_METHOD,
            (true, false, false) => QUADRATIC_METHOD,
            (true, true, false) => QUADRATIC_LARGE_METHOD,
            (false, false, true) => LATTICE_METHOD,
            (false, true, true) => LATTICE_LARGE_METHOD,
            (true, false, true) => QUADRATIC_LATTICE_METHOD,
            (true, true, true) => QUADRATIC_LATTICE_LARGE_METHOD,
        }
        .into(),
        radius: args.radius.unwrap_or(1024),
        b_max: args.b_max.unwrap_or(1024),
        quadratic_denominator: denominator(&fields[1]),
        factor_base: factor_base.into(),
        large_primes,
        special_q,
        cofactor_seed: None,
        quadratic_root: args.quadratic_root,
        quadratic_exceptions: args
            .quadratic_exceptions
            .then_some(exceptional::Version::MaximalOrderAntiV1),
        b_min: args.b_min,
    };
    Ok(job)
}
pub(super) fn collect(args: Args) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let deadline = Instant::now() + Duration::from_secs(args.seconds);
    println!("{}", collect_with(args, stop, deadline, None)?);
    Ok(())
}
fn collect_with(
    args: Args,
    stop: Arc<AtomicBool>,
    deadline: Instant,
    expected: Option<(&Manifest, &VerifiedBase, Option<&storage::Pool>)>,
) -> Result<serde_json::Value> {
    fs::create_dir_all(&args.directory)?;
    let _lock = runtime::JobLock::acquire(&args.directory.join("collection.lock"))?;
    let manifest_path = args.directory.join("manifest.json");
    let fresh = !manifest_path.try_exists()?;
    let mut job = if !fresh {
        if args.factor_base.is_some()
            || args.special_q.is_some()
            || args.special_q_root.is_some()
            || args.special_q_side.is_some()
            || args.quadratic_only
            || args.quadratic_root
            || args.quadratic_exceptions
            || args.radius.is_some()
            || args.b_max.is_some()
            || args.b_min.is_some()
            || args.large_primes.is_some()
            || args.large_prime_bound.is_some()
            || args.cofactor_work.is_some()
        {
            return Err(
                "resume uses the saved factor base, grid and cofactor plan; omit creation options"
                    .into(),
            );
        }
        storage::load(&args.directory, expected.and_then(|(_, _, pool)| pool))?
    } else {
        if args.directory.join("relations.bin").try_exists()? {
            return Err("journal exists without a manifest; refusing replacement".into());
        }
        match expected {
            Some((job, _, _)) => job.clone(),
            None => new_manifest(&args)?,
        }
    };
    let mut ctx = if let Some((expected, base, _)) = expected {
        // A resumed child is untrusted. Bind its complete canonical value to
        // the verified batch before replacing its deserialized base with the
        // exact immutable object covered by the in-memory verification token.
        if !fresh && job.digest()? != expected.digest()? {
            return Err("batch child manifest does not match its saved plan".into());
        }
        job = expected.clone();
        base.context(&job)?
    } else {
        Context::new(&job)?
    };
    if fresh {
        if expected.is_some() {
            // An interrupted initial batch child publication has no journal yet;
            // its temporary manifest can be safely reconstructed from the plan.
            if let Some(pool) = expected.and_then(|(_, _, pool)| pool) {
                pool.save_child(&args.directory, &job)?;
            } else {
                runtime::atomic_json(&manifest_path, &job)?;
            }
        } else {
            crate::save_new(&manifest_path, &job)?;
        }
    }
    if let Some(first) = args.sieve_first {
        if ctx.quadratic_only {
            return Err("--sieve-first requires a two-sided relation collection".into());
        }
        let first = first.index();
        ctx.secondary = Some((first, secondary::ProductTree::new(&ctx.entries[1 - first])));
    }
    let log = journal::Log::open(&args.directory.join("relations.bin"), &job, &ctx, true)?;
    if log.state.bytes > args.max_bytes {
        return Err(
            "existing relation journal exceeds --max-bytes; raise the budget to resume".into(),
        );
    }
    if ctx.model.small.is_some() {
        collect_grid::<u128>(&args, &job, &ctx, log, stop, deadline)
    } else if ctx.model.bits() == 192 {
        collect_grid::<Wide>(&args, &job, &ctx, log, stop, deadline)
    } else {
        collect_grid::<Huge>(&args, &job, &ctx, log, stop, deadline)
    }
}
fn collect_grid<N: Norm>(
    args: &Args,
    job: &Manifest,
    ctx: &Context,
    mut log: journal::Log,
    stop: Arc<AtomicBool>,
    deadline: Instant,
) -> Result<serde_json::Value> {
    let form = N::prepare(&ctx.model);
    let initial = log.state.rows;

    let batch = job
        .large_primes
        .as_ref()
        .map(|_| cofactor::Batch::new())
        .transpose()?;
    let cofactoring = batch.as_ref().map(|batch| Cofactoring {
        batch,
        deadline,
        stop: stop.clone(),
    });
    let mut checkpoint = Instant::now();
    let mut cursor = log.state.cursor;
    let mut pending = Vec::new();
    let mut reason = "grid_finished";
    'outer: while cursor < job.total() {
        let (lo, b) = job.coordinates(cursor);
        let len = BLOCK.min((job.radius as i64 - i64::from(lo) + 1) as usize);
        let lo = lo + ctx.sampling.shift(b);
        let sieves = match &job.special_q {
            Some(plan) => lattice::block_with::<N>(ctx, &form, plan, lo, b, len)?,
            None => block_with::<N>(ctx, &form, lo, b, len),
        };
        for cell in 0..len {
            if stop.load(Ordering::Relaxed) {
                reason = "interrupted";
                break 'outer;
            }
            if Instant::now() >= deadline {
                reason = "time_budget";
                break 'outer;
            }
            match candidate(ctx, job, &sieves, cell, cursor, cofactoring.as_ref())? {
                Candidate::Stopped => {
                    reason = if stop.load(Ordering::Relaxed) {
                        "interrupted"
                    } else {
                        "time_budget"
                    };
                    break 'outer;
                }
                Candidate::Rejected => {}
                Candidate::Accepted(powers) => {
                    let (a, b) = ctx.pair(job, cursor);
                    let row = Row {
                        index: cursor,
                        a,
                        b,
                        forms: ctx.model.strings(a, b),
                        powers,
                        quartic_two_exponent: u32::from(a & 1 != 0 && b & 1 != 0),
                        quadratic_denominator_exponent: -1,
                        full_maps: ctx.vectors(a, b)?,
                    };
                    // An independent resultant/product check is required before durable publication.
                    ctx.verify(job, &row)?;
                    pending.push(row);
                }
            }
            cursor += 1;
            let limit = log.state.rows - initial + pending.len() as u64 >= args.rows;
            if pending.len() == FRAME_ROWS || limit {
                log.append(cursor, &pending, args.max_bytes)?;
                pending.clear();
                checkpoint = Instant::now();
            }
            if limit {
                reason = "row_budget";
                break 'outer;
            }
        }
        if checkpoint.elapsed() >= Duration::from_secs(5) {
            log.append(cursor, &pending, args.max_bytes)?;
            pending.clear();
            checkpoint = Instant::now();
        }
    }
    log.append(cursor, &pending, args.max_bytes)?;
    if let Some((first, tree)) = &ctx.secondary {
        eprintln!(
            "Selective-side collection: {}",
            serde_json::json!({"first_side":if *first==0 {"quartic"} else {"quadratic"},"secondary":tree.statistics()})
        );
    }
    Ok(status(job, &log.state, reason))
}
pub(super) fn verify_file(directory: &Path) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&directory.join("collection.lock"))?;
    let job = load(directory)?;
    let ctx = Context::new(&job)?;
    let log = journal::Log::open(&directory.join("relations.bin"), &job, &ctx, false)?;
    println!("{}", status(&job, &log.state, "verified"));
    Ok(())
}
#[cfg(test)]
mod tests;
