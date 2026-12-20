//! Fixed-width parallel r-adding rho with verified automorphism orbits.
use crate::{
    fixed::Field,
    general::{self, Point},
    native_model::Model,
    Result,
};
use crypto_bigint::{Uint, Word};
use ecdlp_core::{curves::CurveId, rho::SplitMix64};
use num_bigint::BigUint;
use num_traits::Zero;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufReader, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

const BRANCHES: usize = 64;
/// Each walk runs two Brent detectors. The short one stops doubling here:
/// fruitless orbit cycles are short but frequent (about once per 16k steps
/// for negation at 64 branches), and a single unbounded window let a
/// long-lived walk circle one for a large fraction of its age. The long one
/// keeps doubling so long rho cycles without a distinguished point are still
/// found (and usually solve the instance).
const SHORT_BRENT_WINDOW: u64 = 64;
const SHARDS: usize = 64;
const SCHEMA: &str = "ecdlp-participant/native-montgomery-rho/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Orbit {
    None,
    Negation,
    Endomorphism,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Walk<const L: usize> {
    x: Uint<L>,
    y: Uint<L>,
    a: Uint<L>,
    b: Uint<L>,
}
impl<const L: usize> Walk<L> {
    fn infinity() -> Self {
        Self {
            x: Uint::ZERO,
            y: Uint::ZERO,
            a: Uint::ZERO,
            b: Uint::ZERO,
        }
    }
    fn is_infinity(self) -> bool {
        self.x == Uint::ZERO && self.y == Uint::ZERO
    }
    fn key(self) -> (Uint<L>, Uint<L>) {
        (self.x, self.y)
    }
    #[allow(clippy::unnecessary_cast)] // Word is u32 on 32-bit Rust targets.
    fn selector(self) -> u64 {
        let x = self.x.as_words();
        let y = self.y.as_words();
        (x[0] as u64) ^ (y[0] as u64).rotate_left(31) ^ ((x[L - 1] as u64).rotate_left(17))
    }
    fn branch(self) -> usize {
        (self.selector().wrapping_mul(0x9e3779b97f4a7c15) >> 58) as usize
    }
}
struct Engine<const L: usize, const C: u32 = 0> {
    model: Model,
    f: Field<L, C>,
    s: Field<L>,
    curve_a: Uint<L>,
    orbit: Orbit,
    beta: Option<Uint<L>>,
    lambda: Option<Uint<L>>,
}
impl<const L: usize, const C: u32> Engine<L, C> {
    fn representation(&self) -> String {
        if C == 0 {
            self.model.representation().into()
        } else {
            format!("{}+crandall-{C}-v1", self.model.representation())
        }
    }
    fn new(model: Model, orbit: Orbit) -> Result<Self> {
        let f = Field::new(&model.p);
        let s = Field::new(&model.n);
        let automorphism = if orbit == Orbit::Endomorphism {
            model.cubic_automorphism()?
        } else {
            None
        };
        let (beta, lambda) = match automorphism {
            Some((b, l)) => (Some(f.encode(&b)), Some(s.encode(&l))),
            None => (None, None),
        };
        Ok(Self {
            curve_a: f.encode(&model.a),
            model,
            f,
            s,
            orbit,
            beta,
            lambda,
        })
    }
    fn encode(&self, q: Option<(BigUint, BigUint)>, a: &BigUint, b: &BigUint) -> Walk<L> {
        let (x, y) = q
            .map(|(x, y)| (self.f.encode(&x), self.f.encode(&y)))
            .unwrap_or((Uint::ZERO, Uint::ZERO));
        Walk {
            x,
            y,
            a: self.s.encode(a),
            b: self.s.encode(b),
        }
    }
    fn canonical(&self, mut w: Walk<L>) -> Walk<L> {
        if self.orbit == Orbit::None || w.is_infinity() {
            return w;
        }
        if let (Some(beta), Some(lambda)) = (self.beta, self.lambda) {
            let x1 = self.f.mul(w.x, beta);
            let x2 = self.f.mul(x1, beta);
            let turns = if x1 < w.x && x1 <= x2 {
                1
            } else if x2 < w.x && x2 < x1 {
                2
            } else {
                0
            };
            for _ in 0..turns {
                w.x = self.f.mul(w.x, beta);
                w.a = self.s.mul(w.a, lambda);
                w.b = self.s.mul(w.b, lambda);
            }
        }
        let negative = self.f.neg(w.y);
        if negative < w.y {
            w.y = negative;
            w.a = self.s.neg(w.a);
            w.b = self.s.neg(w.b);
        }
        w
    }
    fn seed(&self, rng: &mut SplitMix64) -> Walk<L> {
        loop {
            let a = random_below(&self.model.n, rng);
            let b = random_below(&self.model.n, rng);
            let w = if self.model.tate.is_some() {
                // Bilinearity gives t(aG+bQ)=t(G)^a*t(Q)^b. Use a joint
                // fixed-width exponentiation instead of two curve products
                // and a fresh Miller loop for every random walk seed.
                let g = self.encode(
                    Some(self.model.generator.clone()),
                    &1u32.into(),
                    &0u32.into(),
                );
                let q = self.encode(Some(self.model.q.clone()), &0u32.into(), &1u32.into());
                let table = [Walk::infinity(), g, q, self.raw_add(g, q)];
                let mut point = Walk::infinity();
                for bit in (0..a.bits().max(b.bits())).rev() {
                    point = self.raw_add(point, point);
                    let index = usize::from(a.bit(bit)) + 2 * usize::from(b.bit(bit));
                    if index != 0 {
                        point = self.raw_add(point, table[index]);
                    }
                }
                point
            } else {
                let q = self.model.group.plus(
                    &self.model.group.scale(&self.model.group.generator(), &a),
                    &self.model.group.scale(&self.model.target, &b),
                );
                self.encode(
                    self.model
                        .encode_reference(&q)
                        .expect("validated curve model"),
                    &a,
                    &b,
                )
            };
            if !w.is_infinity() {
                return self.canonical(w);
            }
        }
    }
    fn raw_add(&self, w: Walk<L>, t: Walk<L>) -> Walk<L> {
        let a = self.s.add(w.a, t.a);
        let b = self.s.add(w.b, t.b);
        if w.is_infinity() {
            return Walk { a, b, ..t };
        }
        if t.is_infinity() {
            return Walk { a, b, ..w };
        }
        if self.model.tate.is_some() {
            let ac = self.f.mul(w.x, t.x);
            let bd = self.f.mul(w.y, t.y);
            let x = self.f.sub(ac, bd);
            let y = self.f.sub(
                self.f
                    .sub(self.f.mul(self.f.add(w.x, w.y), self.f.add(t.x, t.y)), ac),
                bd,
            );
            if x == self.f.one && y == Uint::ZERO {
                return Walk {
                    a,
                    b,
                    ..Walk::infinity()
                };
            }
            return Walk { x, y, a, b };
        }
        let (num, den) = if w.x == t.x {
            if self.f.add(w.y, t.y) == Uint::ZERO {
                return Walk {
                    a,
                    b,
                    ..Walk::infinity()
                };
            }
            let xx = self.f.square(w.x);
            (
                self.f.add(self.f.add(self.f.add(xx, xx), xx), self.curve_a),
                self.f.add(w.y, w.y),
            )
        } else {
            (self.f.sub(t.y, w.y), self.f.sub(t.x, w.x))
        };
        let slope = self
            .f
            .mul(num, self.f.inverse(den).expect("nonzero denominator"));
        let x = self.f.sub(self.f.sub(self.f.square(slope), w.x), t.x);
        Walk {
            x,
            y: self.f.sub(self.f.mul(slope, self.f.sub(w.x, x)), w.y),
            a,
            b,
        }
    }
    fn step(&self, w: Walk<L>, table: &[Walk<L>]) -> Walk<L> {
        let next = self.canonical(self.raw_add(w, table[w.branch()]));
        if self.orbit != Orbit::None && !next.is_infinity() && next.branch() == w.branch() {
            self.canonical(self.raw_add(w, w))
        } else {
            next
        }
    }
    fn batch(
        &self,
        walks: &mut [Walk<L>],
        table: &[Walk<L>],
        forced: &[bool],
        scratch: &mut Scratch<L>,
    ) {
        if self.model.tate.is_some() {
            scratch.old.copy_from_slice(walks);
            scratch.correct.clear();
            for (i, w) in walks.iter_mut().enumerate() {
                let old = *w;
                let t = if forced[i] { old } else { table[old.branch()] };
                *w = self.canonical(self.raw_add(old, t));
                if self.orbit != Orbit::None
                    && !forced[i]
                    && !w.is_infinity()
                    && w.branch() == old.branch()
                {
                    *w = self.canonical(self.raw_add(old, old));
                    scratch.correct.push(i);
                }
            }
            return;
        }
        scratch.old.copy_from_slice(walks);
        scratch.correct.clear();
        let mut product = self.f.one;
        for (i, &w) in walks.iter().enumerate() {
            let t = if forced[i] { w } else { table[w.branch()] };
            scratch.next[i] = t;
            let (num, den) = if w.x == t.x {
                if self.f.add(w.y, t.y) == Uint::ZERO {
                    (Uint::ZERO, Uint::ZERO)
                } else {
                    let xx = self.f.square(w.x);
                    (
                        self.f.add(self.f.add(self.f.add(xx, xx), xx), self.curve_a),
                        self.f.add(w.y, w.y),
                    )
                }
            } else {
                (self.f.sub(t.y, w.y), self.f.sub(t.x, w.x))
            };
            scratch.num[i] = num;
            scratch.den[i] = den;
            if den != Uint::ZERO {
                product = self.f.mul(product, den);
            }
            scratch.prefix[i] = product;
        }
        let mut inverse = self.f.inverse(product).expect("nonzero batch product");
        for i in (0..walks.len()).rev() {
            let w = walks[i];
            let t = scratch.next[i];
            let next = if scratch.den[i] == Uint::ZERO {
                self.raw_add(w, t)
            } else {
                let prev = if i == 0 {
                    self.f.one
                } else {
                    scratch.prefix[i - 1]
                };
                let di = self.f.mul(inverse, prev);
                inverse = self.f.mul(inverse, scratch.den[i]);
                let slope = self.f.mul(scratch.num[i], di);
                let x = self.f.sub(self.f.sub(self.f.square(slope), w.x), t.x);
                Walk {
                    x,
                    y: self.f.sub(self.f.mul(slope, self.f.sub(w.x, x)), w.y),
                    a: self.s.add(w.a, t.a),
                    b: self.s.add(w.b, t.b),
                }
            };
            walks[i] = self.canonical(next);
            if self.orbit != Orbit::None
                && !forced[i]
                && !walks[i].is_infinity()
                && walks[i].branch() == w.branch()
            {
                scratch.correct.push(i);
            }
        }
        // Bos-Kleinjung-Lenstra doubling-based short-cycle reduction. Corrective
        // doublings share a second inverse; the common r-adding path has one.
        if !scratch.correct.is_empty() {
            product = self.f.one;
            for &i in &scratch.correct {
                let den = self.f.add(scratch.old[i].y, scratch.old[i].y);
                scratch.den[i] = den;
                if den != Uint::ZERO {
                    product = self.f.mul(product, den);
                }
                scratch.prefix[i] = product;
            }
            inverse = self
                .f
                .inverse(product)
                .expect("nonzero corrective batch product");
            for k in (0..scratch.correct.len()).rev() {
                let i = scratch.correct[k];
                let w = scratch.old[i];
                let den = scratch.den[i];
                if den == Uint::ZERO {
                    walks[i] = self.canonical(self.raw_add(w, w));
                    continue;
                }
                let prev = if k == 0 {
                    self.f.one
                } else {
                    scratch.prefix[scratch.correct[k - 1]]
                };
                let di = self.f.mul(inverse, prev);
                inverse = self.f.mul(inverse, den);
                let xx = self.f.square(w.x);
                let num = self.f.add(self.f.add(self.f.add(xx, xx), xx), self.curve_a);
                let slope = self.f.mul(num, di);
                let x = self.f.sub(self.f.square(slope), self.f.add(w.x, w.x));
                walks[i] = self.canonical(Walk {
                    x,
                    y: self.f.sub(self.f.mul(slope, self.f.sub(w.x, x)), w.y),
                    a: self.s.add(w.a, w.a),
                    b: self.s.add(w.b, w.b),
                });
            }
        }
    }
    fn recover(&self, w: Walk<L>, old: Walk<L>) -> Option<BigUint> {
        let inverse = self.s.inverse(self.s.sub(w.b, old.b))?;
        let d = self.s.decode(self.s.mul(self.s.sub(old.a, w.a), inverse));
        (!d.is_zero()
            && self.model.group.scale(&self.model.group.generator(), &d) == self.model.target)
            .then_some(d)
    }
    fn valid(&self, w: Walk<L>) -> bool {
        if w.is_infinity()
            || w.x >= self.f.modulus
            || w.y >= self.f.modulus
            || w.a >= self.s.modulus
            || w.b >= self.s.modulus
        {
            return false;
        }
        if self.model.tate.is_some() {
            return self.f.add(self.f.square(w.x), self.f.square(w.y)) == self.f.one
                && !(w.x == self.f.one && w.y == Uint::ZERO)
                && self.canonical(w) == w;
        }
        self.f.square(w.y)
            == self.f.add(
                self.f.add(
                    self.f.mul(self.f.square(w.x), w.x),
                    self.f.mul(self.curve_a, w.x),
                ),
                self.f.encode(&self.model.b),
            )
            && self.canonical(w) == w
    }
}
// Both Brent anchors can match the same point. A short-cycle pair may have
// identical coefficients while the older long anchor still recovers the log.
fn recover_from_anchors<const L: usize, const C: u32>(
    engine: &Engine<L, C>,
    w: Walk<L>,
    short: Option<Walk<L>>,
    long: Option<Walk<L>>,
) -> Option<BigUint> {
    short
        .and_then(|anchor| engine.recover(w, anchor))
        .or_else(|| long.and_then(|anchor| engine.recover(w, anchor)))
}
struct Scratch<const L: usize> {
    old: Vec<Walk<L>>,
    next: Vec<Walk<L>>,
    num: Vec<Uint<L>>,
    den: Vec<Uint<L>>,
    prefix: Vec<Uint<L>>,
    correct: Vec<usize>,
}
impl<const L: usize> Scratch<L> {
    fn new(n: usize) -> Self {
        Self {
            old: vec![Walk::infinity(); n],
            next: vec![Walk::infinity(); n],
            num: vec![Uint::ZERO; n],
            den: vec![Uint::ZERO; n],
            prefix: vec![Uint::ZERO; n],
            correct: Vec::with_capacity(n),
        }
    }
}
struct Tracker<const L: usize> {
    anchor: Walk<L>,
    power: u64,
    lam: u64,
    short_anchor: Walk<L>,
    short_power: u64,
    short_lam: u64,
    steps: u64,
    force: bool,
}
impl<const L: usize> Tracker<L> {
    fn new(w: Walk<L>) -> Self {
        Self {
            anchor: w,
            power: 1,
            lam: 0,
            short_anchor: w,
            short_power: 1,
            short_lam: 0,
            steps: 0,
            force: false,
        }
    }
}

fn random_below(n: &BigUint, rng: &mut SplitMix64) -> BigUint {
    loop {
        let mut bytes = vec![0u8; n.bits().div_ceil(8) as usize];
        for chunk in bytes.chunks_mut(8) {
            let r = rng.next_u64().to_le_bytes();
            chunk.copy_from_slice(&r[..chunk.len()]);
        }
        if !n.bits().is_multiple_of(8) {
            *bytes.last_mut().unwrap() &= (1u8 << (n.bits() % 8)) - 1;
        }
        let a = BigUint::from_bytes_le(&bytes);
        if &a < n {
            return a;
        }
    }
}
pub struct Options<'a> {
    pub threads: usize,
    pub dp_bits: u32,
    pub seed: u64,
    pub seconds: u64,
    pub max_points: usize,
    pub checkpoint: Option<&'a Path>,
    pub orbit: Orbit,
}
pub struct Stats {
    pub scalar: Option<BigUint>,
    pub ops: u64,
    pub dps: usize,
    pub compute_ms: u64,
    pub reason: &'static str,
    pub cycle_escapes: u64,
    pub orbit_size: u32,
}
#[derive(Serialize, Deserialize)]
struct DiskEntry {
    x: String,
    y: String,
    a: String,
    b: String,
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    curve: String,
    target: String,
    seed: u64,
    dp_bits: u32,
    orbit: Orbit,
    representation: String,
    ops: u64,
    compute_ms: u64,
    entries: Vec<DiskEntry>,
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    snapshot: Snapshot,
    sha256: String,
}
#[derive(Deserialize)]
struct CheckpointProbe {
    snapshot: CheckpointRepresentation,
}
#[derive(Deserialize)]
struct CheckpointRepresentation {
    representation: String,
}

pub fn checkpoint_representation(path: &Path) -> Result<String> {
    if fs::metadata(path)?.len() > 512 * 1024 * 1024 {
        return Err("native checkpoint exceeds 512 MiB".into());
    }
    // Deserialize the header while discarding entries, so routing never needs
    // to allocate the (potentially large) distinguished-point table.
    let probe: CheckpointProbe = serde_json::from_reader(BufReader::new(File::open(path)?))?;
    Ok(probe.snapshot.representation)
}
type Shard<const L: usize> = Mutex<HashMap<(Uint<L>, Uint<L>), Walk<L>>>;
fn save<const L: usize, const C: u32>(
    path: &Path,
    mut s: Snapshot,
    shards: &[Shard<L>],
    engine: &Engine<L, C>,
) -> Result<()> {
    for shard in shards {
        for w in shard.lock().unwrap().values() {
            s.entries.push(DiskEntry {
                x: engine.f.decode(w.x).to_str_radix(16),
                y: engine.f.decode(w.y).to_str_radix(16),
                a: engine.s.decode(w.a).to_str_radix(16),
                b: engine.s.decode(w.b).to_str_radix(16),
            });
        }
    }
    let sha256 = hex::encode(Sha256::digest(serde_json::to_vec(&s)?));
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let tmp = crate::runtime::sidecar(path, ".native.tmp");
    let mut file = File::create(&tmp)?;
    serde_json::to_writer(
        &mut file,
        &Envelope {
            snapshot: s,
            sha256,
        },
    )?;
    file.flush()?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)?;
    Ok(())
}
fn load<const L: usize, const C: u32>(
    path: &Path,
    id: CurveId,
    engine: &Engine<L, C>,
    o: &Options<'_>,
    shards: &[Shard<L>],
) -> Result<(u64, u64, usize)> {
    if fs::metadata(path)?.len() > 512 * 1024 * 1024 {
        return Err("native checkpoint exceeds 512 MiB".into());
    }
    let e: Envelope = serde_json::from_reader(BufReader::new(File::open(path)?))?;
    let s = e.snapshot;
    if e.sha256 != hex::encode(Sha256::digest(serde_json::to_vec(&s)?)) {
        return Err("native checkpoint checksum mismatch".into());
    }
    if s.schema != SCHEMA
        || s.curve != id.as_str()
        || s.target != hex::encode(engine.model.group.key(&engine.model.target))
        || s.seed != o.seed
        || s.dp_bits != o.dp_bits
        || s.orbit != o.orbit
        || s.representation != engine.representation()
    {
        return Err("native checkpoint engine, target, seed, DP or orbit mismatch".into());
    }
    if s.entries.len() > o.max_points {
        return Err("native checkpoint exceeds point cap".into());
    }
    let count = s.entries.len();
    for e in s.entries {
        let parse = |s: &str| {
            BigUint::parse_bytes(s.as_bytes(), 16).ok_or("invalid native checkpoint integer")
        };
        let (x, y, a, b) = (parse(&e.x)?, parse(&e.y)?, parse(&e.a)?, parse(&e.b)?);
        if x >= engine.model.p || y >= engine.model.p || a >= engine.model.n || b >= engine.model.n
        {
            return Err("out-of-range native checkpoint integer".into());
        }
        let w = engine.encode(Some((x, y)), &a, &b);
        if !engine.valid(w) || w.selector() & ((1u64 << o.dp_bits) - 1) != 0 {
            return Err("invalid native checkpoint point".into());
        }
        let shard = ((w.selector() >> o.dp_bits) as usize) & (SHARDS - 1);
        if shards[shard].lock().unwrap().insert(w.key(), w).is_some() {
            return Err("duplicate native checkpoint point".into());
        }
    }
    Ok((s.ops, s.compute_ms, count))
}
fn reserve(count: &AtomicUsize, limit: usize) -> bool {
    let mut n = count.load(Ordering::Relaxed);
    while n < limit {
        match count.compare_exchange_weak(n, n + 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(observed) => n = observed,
        }
    }
    false
}
pub fn solve(id: CurveId, target: &Point, o: Options<'_>) -> Result<Stats> {
    solve_model(id, Model::new(id, target)?, o)
}
pub fn supported(id: CurveId) -> bool {
    let bits = match general::Group::for_curve(id) {
        general::Group::Big(curve) => curve.p.bits().max(curve.n.bits()),
        general::Group::Ed => 255,
        general::Group::Ed448 => 448,
        general::Group::FourQ => return false,
        general::Group::Char3(_) => return false,
    };
    bits <= 9 * u64::from(Word::BITS)
}
pub fn solve_mov(id: CurveId, target: &Point, o: Options<'_>) -> Result<Stats> {
    solve_model(id, Model::mov(id, target)?, o)
}
pub fn crandall_supported(id: CurveId) -> bool {
    Word::BITS == 64
        && matches!(
            id,
            CurveId::Ecdlp36
                | CurveId::Ecdlp52
                | CurveId::Ecdlp64
                | CurveId::Ecdlp80
                | CurveId::Ecdlp96
                | CurveId::Ss36
                | CurveId::Ss52
        )
}
pub fn solve_crandall(id: CurveId, target: &Point, o: Options<'_>) -> Result<Stats> {
    if !crandall_supported(id) {
        return Err("Crandall CPU requires a supported small curve and a 64-bit build".into());
    }
    validate_options(&o)?;
    let model = Model::new(id, target)?;
    match id {
        CurveId::Ecdlp36 => solve_inner::<1, 36>(id, model, o),
        CurveId::Ecdlp52 => solve_inner::<1, 52>(id, model, o),
        CurveId::Ecdlp64 => solve_inner::<1, 64>(id, model, o),
        CurveId::Ecdlp80 => solve_inner::<2, 80>(id, model, o),
        CurveId::Ecdlp96 => solve_inner::<2, 96>(id, model, o),
        CurveId::Ss36 => solve_inner::<1, 38>(id, model, o),
        CurveId::Ss52 => solve_inner::<1, 54>(id, model, o),
        _ => unreachable!("validated curve"),
    }
}
fn validate_options(o: &Options<'_>) -> Result<()> {
    if o.threads == 0
        || o.seconds == 0
        || !(1..=30).contains(&o.dp_bits)
        || o.max_points == 0
        || o.max_points > 1000000
    {
        return Err("invalid native solve limits".into());
    }
    Ok(())
}
fn solve_model(id: CurveId, model: Model, o: Options<'_>) -> Result<Stats> {
    validate_options(&o)?;
    match model
        .p
        .bits()
        .max(model.n.bits())
        .div_ceil(u64::from(Word::BITS))
    {
        1 => solve_inner::<1, 0>(id, model, o),
        2 => solve_inner::<2, 0>(id, model, o),
        3 => solve_inner::<3, 0>(id, model, o),
        4 => solve_inner::<4, 0>(id, model, o),
        5 => solve_inner::<5, 0>(id, model, o),
        6 => solve_inner::<6, 0>(id, model, o),
        7 => solve_inner::<7, 0>(id, model, o),
        8 => solve_inner::<8, 0>(id, model, o),
        9 => solve_inner::<9, 0>(id, model, o),
        _ => Err("unsupported native limb count".into()),
    }
}
fn solve_inner<const L: usize, const C: u32>(
    id: CurveId,
    model: Model,
    o: Options<'_>,
) -> Result<Stats> {
    let _checkpoint_lock = crate::runtime::lock_checkpoint(o.checkpoint)?;
    let start = Instant::now();
    let engine = Engine::<L, C>::new(model, o.orbit)?;
    let target =
        engine.canonical(engine.encode(Some(engine.model.q.clone()), &0u32.into(), &1u32.into()));
    if !engine.valid(target) {
        return Err("native target/model validation failed".into());
    }
    let orbit_size = if o.orbit == Orbit::None {
        1
    } else if engine.beta.is_some() {
        6
    } else {
        2
    };
    let shards: Vec<Shard<L>> = (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
    let (old_ops, old_ms, old_count) = match o.checkpoint.filter(|p| p.exists()) {
        Some(p) => load(p, id, &engine, &o, &shards)?,
        None => (0, 0, 0),
    };
    let count = AtomicUsize::new(old_count);
    let ops = AtomicU64::new(old_ops);
    let escapes = AtomicU64::new(0);
    let done = AtomicBool::new(false);
    let capped = AtomicBool::new(false);
    let result = Mutex::new(None);
    let mut rng = SplitMix64::new(o.seed);
    let table: Vec<_> = (0..BRANCHES).map(|_| engine.seed(&mut rng)).collect();
    let fresh = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64;
    let batch = if L <= 2 { 128 } else { 64 };
    let mask = (1u64 << o.dp_bits) - 1;
    let header = || Snapshot {
        schema: SCHEMA.into(),
        curve: id.as_str().into(),
        target: hex::encode(engine.model.group.key(&engine.model.target)),
        seed: o.seed,
        dp_bits: o.dp_bits,
        orbit: o.orbit,
        representation: engine.representation(),
        ops: ops.load(Ordering::Relaxed),
        compute_ms: old_ms + start.elapsed().as_millis() as u64,
        entries: Vec::new(),
    };
    std::thread::scope(|scope| {
        for tid in 0..o.threads {
            let (engine, table, shards, o, count, ops, escapes, done, capped, result) = (
                &engine, &table, &shards, &o, &count, &ops, &escapes, &done, &capped, &result,
            );
            scope.spawn(move || {
                let mut rng =
                    SplitMix64::new(fresh ^ (tid as u64).wrapping_mul(0x9e3779b97f4a7c15));
                let mut current = engine.seed(&mut rng);
                let mut walks = Vec::with_capacity(batch);
                for _ in 0..batch {
                    walks.push(current);
                    let t = table[(rng.next_u64() as usize) & (BRANCHES - 1)];
                    current = engine.canonical(engine.raw_add(current, t));
                    if current.is_infinity() {
                        current = engine.seed(&mut rng);
                    }
                }
                let mut trackers: Vec<_> = walks.iter().copied().map(Tracker::new).collect();
                let mut forced = vec![false; batch];
                let mut scratch = Scratch::new(batch);
                while !done.load(Ordering::Relaxed)
                    && start.elapsed() < Duration::from_secs(o.seconds)
                {
                    for (force, t) in forced.iter_mut().zip(&trackers) {
                        *force = t.force;
                    }
                    engine.batch(&mut walks, table, &forced, &mut scratch);
                    ops.fetch_add(
                        batch as u64 + scratch.correct.len() as u64,
                        Ordering::Relaxed,
                    );
                    for i in 0..batch {
                        let mut w = walks[i];
                        let tracker = &mut trackers[i];
                        tracker.force = false;
                        if w.is_infinity() {
                            w = engine.seed(&mut rng);
                            *tracker = Tracker::new(w);
                        }
                        tracker.steps += 1;
                        tracker.lam += 1;
                        tracker.short_lam += 1;
                        let short_hit = w.key() == tracker.short_anchor.key();
                        let long_hit = w.key() == tracker.anchor.key();
                        let cycle_lam = if short_hit {
                            Some(tracker.short_lam)
                        } else if long_hit {
                            Some(tracker.lam)
                        } else {
                            None
                        };
                        if let Some(lam) = cycle_lam {
                            if let Some(d) = recover_from_anchors(
                                engine,
                                w,
                                short_hit.then_some(tracker.short_anchor),
                                long_hit.then_some(tracker.anchor),
                            ) {
                                *result.lock().unwrap() = Some(d);
                                done.store(true, Ordering::Release);
                                break;
                            }
                            if lam <= 256 {
                                // Pick the same cycle representative regardless of entry phase.
                                let mut representative = w;
                                let mut next = w;
                                for _ in 1..lam {
                                    next = engine.step(next, table);
                                    if next.key() < representative.key() {
                                        representative = next;
                                    }
                                }
                                ops.fetch_add(lam.saturating_sub(1), Ordering::Relaxed);
                                w = representative;
                                if w.is_infinity() {
                                    w = engine.seed(&mut rng);
                                }
                                *tracker = Tracker::new(w);
                                tracker.force = true;
                            } else {
                                w = engine.seed(&mut rng);
                                *tracker = Tracker::new(w);
                            }
                            escapes.fetch_add(1, Ordering::Relaxed);
                        } else {
                            if tracker.lam == tracker.power {
                                tracker.anchor = w;
                                tracker.power = tracker.power.saturating_mul(2);
                                tracker.lam = 0;
                            }
                            if tracker.short_lam == tracker.short_power {
                                tracker.short_anchor = w;
                                tracker.short_power =
                                    (tracker.short_power * 2).min(SHORT_BRENT_WINDOW);
                                tracker.short_lam = 0;
                            }
                        }
                        if w.selector() & mask == 0 {
                            tracker.steps = 0;
                            let shard = ((w.selector() >> o.dp_bits) as usize) & (SHARDS - 1);
                            let mut map = shards[shard].lock().unwrap();
                            if let Some(&old) = map.get(&w.key()) {
                                drop(map);
                                if let Some(d) = engine.recover(w, old) {
                                    *result.lock().unwrap() = Some(d);
                                    done.store(true, Ordering::Release);
                                    break;
                                }
                            } else if reserve(count, o.max_points) {
                                map.insert(w.key(), w);
                            } else {
                                capped.store(true, Ordering::Relaxed);
                                done.store(true, Ordering::Release);
                                break;
                            }
                        } else if tracker.steps > 32 * (1u64 << o.dp_bits) {
                            w = engine.seed(&mut rng);
                            *tracker = Tracker::new(w);
                        }
                        walks[i] = w;
                    }
                }
                done.store(true, Ordering::Release);
            });
        }
        let mut reported = Instant::now();
        let mut checkpointed = Instant::now();
        while !done.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            if reported.elapsed() >= Duration::from_secs(10) {
                eprintln!("[native {} orbit={orbit_size}] {:.1}s | {:.2} M ops/s | {} DPs | {} cycle escapes",id.as_str(),start.elapsed().as_secs_f64(),(ops.load(Ordering::Relaxed)-old_ops) as f64/start.elapsed().as_secs_f64()/1e6,count.load(Ordering::Relaxed),escapes.load(Ordering::Relaxed));
                reported = Instant::now();
            }
            if checkpointed.elapsed() >= Duration::from_secs(300) {
                if let Some(p) = o.checkpoint {
                    if let Err(e) = save(p, header(), &shards, &engine) {
                        eprintln!("Native checkpoint failed: {e}");
                    }
                }
                checkpointed = Instant::now();
            }
        }
    });
    let scalar = result.lock().unwrap().clone();
    if let Some(p) = o.checkpoint {
        if let Err(e) = save(p, header(), &shards, &engine) {
            if scalar.is_none() {
                return Err(e);
            }
            eprintln!("Native checkpoint failed; preserving solved proof: {e}");
        }
    }
    Ok(Stats {
        reason: if scalar.is_some() {
            "solved"
        } else if capped.load(Ordering::Relaxed) {
            "point limit"
        } else {
            "time limit"
        },
        scalar,
        ops: ops.load(Ordering::Relaxed),
        dps: count.load(Ordering::Relaxed),
        compute_ms: old_ms + start.elapsed().as_millis() as u64,
        cycle_escapes: escapes.load(Ordering::Relaxed),
        orbit_size,
    })
}

pub fn benchmark(
    id: CurveId,
    threads: usize,
    seconds: u64,
    orbit: Orbit,
    mov: bool,
) -> Result<serde_json::Value> {
    let group = general::Group::for_curve(id);
    let secret = BigUint::from(0x123456789abcdefu64) % group.order();
    let target = group.scale(&group.generator(), &secret);
    let solve_engine = if mov { solve_mov } else { solve };
    let s = solve_engine(
        id,
        &target,
        Options {
            threads,
            dp_bits: if group.order().bits() <= 36 { 6 } else { 18 },
            seed: 42,
            seconds,
            max_points: 1000000,
            checkpoint: None,
            orbit,
        },
    )?;
    if let Some(ref d) = s.scalar {
        if d != &secret {
            return Err("native benchmark known-answer failure".into());
        }
    }
    Ok(
        serde_json::json!({"curve":id.as_str(),"backend":if mov{"native-mov-fp2-v1"}else{"native-montgomery-rho-v1"},"orbit":orbit,"orbit_size":s.orbit_size,"threads":threads,"ops":s.ops,"compute_ms":s.compute_ms,"ops_per_second":s.ops as f64/(s.compute_ms as f64/1000.).max(1e-6),"dps":s.dps,"cycle_escapes":s.cycle_escapes,"recovered":s.scalar.is_some(),"reason":s.reason,"kernel_only":true}),
    )
}
#[cfg(test)]
mod tests;
