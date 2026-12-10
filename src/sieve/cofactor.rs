//! Budgeted native factorization with deterministic small-prime tests and
//! proof-producing large-prime certification. Probable primes are never factors.
use crate::{
    fixed::{self, Field},
    Result,
};
use crypto_bigint::Uint;
use ecdlp_core::rho::SplitMix64;
use num_bigint::BigUint;
use num_traits::{One, ToPrimitive, Zero};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
mod ecm;
mod pminus1;

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Method {
    Auto,
    Rho,
    Ecm,
    #[value(name = "p-1")]
    PMinusOne,
}

const SCHEMA: &str = "ecdlp-participant/sieve-cofactor/v1";
pub(super) const MR64: [u64; 7] = [2, 325, 9375, 28178, 450775, 9780504, 1795265022];
const SCREEN: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
const MAX_PROOFS: usize = 1024;
const MAX_SPLITS: usize = 1024;
const MAX_BYTES: u64 = 1048576;

pub(super) struct Args {
    pub number: Option<String>,
    pub resume: Option<PathBuf>,
    pub out: PathBuf,
    pub work: u64,
    pub seconds: u64,
    pub trial_bound: u32,
    pub seed: u64,
    pub method: Method,
    pub ecm_b1: u32,
    pub ecm_b2: u32,
    pub ecm_curves: u32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Factor {
    prime: String,
    exponent: u32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Divisor {
    prime: String,
    exponent: u32,
    witness: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "kebab-case", deny_unknown_fields)]
enum Proof {
    DeterministicMr64,
    Pocklington { divisors: Vec<Divisor> },
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PrimeProof {
    number: String,
    proof: Proof,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Split {
    number: String,
    divisor: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Certificate {
    schema: String,
    number: String,
    factors: Vec<Factor>,
    unresolved: Vec<String>,
    remainder: String,
    prime_proofs: Vec<PrimeProof>,
    splits: Vec<Split>,
    complete: bool,
    stop_reason: String,
    work_used: u64,
    next_seed: u64,
}
fn integer(s: &str) -> Result<BigUint> {
    let value = super::polynomial::integer(s)?
        .to_biguint()
        .ok_or("cofactor integers must be positive")?;
    if value.is_zero() {
        return Err("cofactor integers must be positive".into());
    }
    Ok(value)
}
fn gcd(mut a: BigUint, mut b: BigUint) -> BigUint {
    while !b.is_zero() {
        let r = &a % &b;
        a = b;
        b = r;
    }
    a
}

struct Work {
    limit: u64,
    used: u64,
    deadline: Instant,
    stop: Arc<AtomicBool>,
    reason: Option<&'static str>,
}
impl Work {
    fn new(limit: u64, seconds: u64, stop: Arc<AtomicBool>) -> Self {
        Self {
            limit,
            used: 0,
            deadline: Instant::now() + Duration::from_secs(seconds),
            stop,
            reason: None,
        }
    }
    fn check(&mut self) -> bool {
        if self.reason.is_some() {
            return false;
        }
        if self.stop.load(Ordering::Relaxed) {
            self.reason = Some("interrupted");
        } else if Instant::now() >= self.deadline {
            self.reason = Some("time-limit");
        }
        self.reason.is_none()
    }
    fn take(&mut self, count: u64) -> bool {
        if self.reason.is_some() {
            return false;
        }
        if count > self.limit - self.used {
            self.reason = Some("work-limit");
            return false;
        }
        let previous = self.used;
        self.used += count;
        if previous >> 10 != self.used >> 10 {
            return self.check();
        }
        true
    }
}
struct Arithmetic<const L: usize> {
    field: Field<L>,
    n: BigUint,
}
impl<const L: usize> Arithmetic<L> {
    fn new(n: &BigUint) -> Self {
        Self {
            field: Field::new(n),
            n: n.clone(),
        }
    }
    fn power(&self, a: &BigUint, e: &BigUint, work: &mut Work) -> Option<Uint<L>> {
        let base = self.field.encode(&(a % &self.n));
        let mut out = self.field.one;
        for bit in (0..e.bits()).rev() {
            if !work.take(1) {
                return None;
            }
            out = self.field.square(out);
            if e.bit(bit) {
                if !work.take(1) {
                    return None;
                }
                out = self.field.mul(out, base);
            }
        }
        Some(out)
    }
    fn screen(&self, bases: &[u64], work: &mut Work) -> Option<bool> {
        let n1 = &self.n - 1u32;
        let s = n1.trailing_zeros().unwrap();
        let d = &n1 >> s as usize;
        let negative = self.field.neg(self.field.one);
        for &a in bases {
            let a = BigUint::from(a) % &self.n;
            if a.is_zero() {
                continue;
            }
            let mut x = self.power(&a, &d, work)?;
            if x == self.field.one || x == negative {
                continue;
            }
            let mut accepted = false;
            for _ in 1..s {
                if !work.take(1) {
                    return None;
                }
                x = self.field.square(x);
                if x == negative {
                    accepted = true;
                    break;
                }
            }
            if !accepted {
                return Some(false);
            }
        }
        Some(true)
    }
    fn witness(&self, q: &BigUint, a: u64, work: &mut Work) -> Option<(bool, bool)> {
        let a = BigUint::from(a);
        let n1 = &self.n - 1u32;
        if self.power(&a, &n1, work)? != self.field.one {
            return Some((false, true));
        }
        let x = self.power(&a, &(&n1 / q), work)?;
        if !work.take(1) {
            return None;
        }
        // R is coprime to odd n, so gcd of the Montgomery residue equals gcd
        // of the ordinary value. Avoid a conversion at each batched gcd.
        let g = gcd(
            fixed::integer(self.field.sub(x, self.field.one)),
            self.n.clone(),
        );
        Some((g.is_one(), false))
    }
    fn rho(&self, rng: &mut SplitMix64, work: &mut Work) -> Option<BigUint> {
        self.rho_limit(rng, work, u64::MAX)
    }
    fn rho_limit(&self, rng: &mut SplitMix64, work: &mut Work, allowance: u64) -> Option<BigUint> {
        let ceiling = work.used.saturating_add(allowance);
        let f = self.field;
        let random = |rng: &mut SplitMix64| {
            let bytes: Vec<_> = (0..self.n.bits().div_ceil(64))
                .flat_map(|_| rng.next_u64().to_le_bytes())
                .collect();
            f.encode(&(BigUint::from_bytes_le(&bytes) % (&self.n - 1u32) + 1u32))
        };
        while work.check() {
            let mut y = random(rng);
            let c = random(rng);
            let mut r = 1u64;
            let mut g = BigUint::one();
            let mut x = y;
            let mut saved = y;
            while g.is_one() {
                x = y;
                for _ in 0..r {
                    if work.used >= ceiling {
                        return None;
                    }
                    if !work.take(2) {
                        return None;
                    }
                    y = f.add(f.square(y), c);
                }
                let mut k = 0;
                while k < r && g.is_one() {
                    saved = y;
                    let mut product = f.one;
                    for _ in 0..128u64.min(r - k) {
                        if work.used >= ceiling {
                            return None;
                        }
                        if !work.take(4) {
                            return None;
                        }
                        y = f.add(f.square(y), c);
                        product = f.mul(product, f.sub(x, y));
                    }
                    if !work.take(1) {
                        return None;
                    }
                    g = gcd(fixed::integer(product), self.n.clone());
                    k += 128u64.min(r - k);
                }
                r = r.checked_mul(2)?;
            }
            if g == self.n {
                for _ in 0..128 {
                    if work.used >= ceiling {
                        return None;
                    }
                    if !work.take(3) {
                        return None;
                    }
                    saved = f.add(f.square(saved), c);
                    g = gcd(fixed::integer(f.sub(x, saved)), self.n.clone());
                    if !g.is_one() {
                        break;
                    }
                }
            }
            if g > BigUint::one() && g < self.n {
                return Some(g);
            }
        }
        None
    }
    fn find_factor(
        &self,
        method: Method,
        plan: &ecm::Plan,
        rng: &mut SplitMix64,
        work: &mut Work,
    ) -> Option<BigUint> {
        match method {
            Method::Rho => self.rho(rng, work),
            Method::Ecm => self.ecm(plan, rng, work),
            Method::PMinusOne => self.pminus1(plan, work, 3),
            Method::Auto => {
                if self.n.bits() <= 64 {
                    return self.rho(rng, work);
                }
                if let Some(factor) = self.rho_limit(rng, work, 65536) {
                    return Some(factor);
                }
                if let Some(factor) = self.ecm(plan, rng, work) {
                    return Some(factor);
                }
                self.rho(rng, work)
            }
        }
    }
}
macro_rules! arithmetic {
    ($n:expr,$operation:ident,$($arg:expr),*)=>{{match $n.bits().div_ceil(u64::from(crypto_bigint::Word::BITS)) {
        1=>Arithmetic::<1>::new($n).$operation($($arg),*),2=>Arithmetic::<2>::new($n).$operation($($arg),*),
        3=>Arithmetic::<3>::new($n).$operation($($arg),*),4=>Arithmetic::<4>::new($n).$operation($($arg),*),
        5=>Arithmetic::<5>::new($n).$operation($($arg),*),6=>Arithmetic::<6>::new($n).$operation($($arg),*),
        7=>Arithmetic::<7>::new($n).$operation($($arg),*),8=>Arithmetic::<8>::new($n).$operation($($arg),*),_=>None,
    }}};
}
fn screen(n: &BigUint, work: &mut Work) -> Option<bool> {
    if !work.take(1) {
        return None;
    }
    if *n == BigUint::from(2u32) || *n == BigUint::from(3u32) {
        return Some(true);
    }
    if *n < BigUint::from(2u32) || !n.bit(0) {
        return Some(false);
    }
    let bases: &[u64] = if n.bits() <= 64 { &MR64 } else { &SCREEN };
    arithmetic!(n, screen, bases, work)
}

#[derive(Default)]
struct Partial {
    factors: BTreeMap<BigUint, u32>,
    pending: Vec<BigUint>,
    product: BigUint,
}
impl Partial {
    fn new(pending: Vec<BigUint>) -> Self {
        Self {
            pending,
            product: BigUint::one(),
            ..Self::default()
        }
    }
    fn record(&mut self, q: &BigUint) {
        *self.factors.entry(q.clone()).or_default() += 1;
        self.product *= q;
    }
    fn enough(&self, target: Option<&BigUint>) -> bool {
        target.is_some_and(|n| &self.product * &self.product > *n)
    }
}
enum Verdict {
    Prime,
    Composite,
    Unknown,
}
/// Shared immutable ECM setup, with fresh per-residue proof/split caches. This
/// avoids growing a single engine's proof limit across an entire sieve job.
pub(super) struct Batch {
    plan: Arc<ecm::Plan>,
    small: Arc<[u32]>,
}
pub(super) enum BatchResult {
    Complete(Vec<(u64, u32)>),
    Unresolved,
    Stopped,
}
impl Batch {
    pub(super) fn new() -> Result<Self> {
        Ok(Self {
            plan: Arc::new(ecm::Plan::new(2000, 20000, 64)?),
            small: Arc::from([]),
        })
    }
    /// The sieve already removed small ordinary primes. Work exhaustion rejects
    /// this candidate; cancellation/deadline exhaustion must preserve its cursor.
    pub(super) fn factor(
        &self,
        n: u128,
        limit: u64,
        seed: u64,
        deadline: Instant,
        stop: Arc<AtomicBool>,
    ) -> Result<BatchResult> {
        self.factor_big(&BigUint::from(n), limit, seed, deadline, stop)
    }
    /// Initial field splits can exceed a sieve's 128-bit residual envelope.
    /// The factors returned here still require deterministic 64-bit proofs.
    pub(super) fn factor_big(
        &self,
        n: &BigUint,
        limit: u64,
        seed: u64,
        deadline: Instant,
        stop: Arc<AtomicBool>,
    ) -> Result<BatchResult> {
        if n.is_zero() {
            return Err("zero sieve cofactor".into());
        }
        if stop.load(Ordering::Relaxed) || Instant::now() >= deadline {
            return Ok(BatchResult::Stopped);
        }
        if n.bits() > 8 * u64::from(crypto_bigint::Word::BITS) {
            return Ok(BatchResult::Unresolved);
        }
        let number = n.clone();
        let mut engine = Engine {
            work: Work {
                limit,
                used: 0,
                deadline,
                stop,
                reason: None,
            },
            rng: SplitMix64::new(seed),
            small: self.small.clone(),
            proofs: BTreeMap::new(),
            splits: BTreeMap::new(),
            method: Method::Auto,
            ecm: self.plan.clone(),
        };
        let result = engine.factor(vec![number.clone()], None, 0);
        if matches!(engine.work.reason, Some("time-limit" | "interrupted")) {
            return Ok(BatchResult::Stopped);
        }
        if !result.pending.is_empty() {
            return Ok(BatchResult::Unresolved);
        }
        let mut factors = Vec::new();
        let mut product = BigUint::one();
        for (prime, exponent) in result.factors {
            // Batch consumers accept only deterministic 64-bit prime proofs.
            let Some(value) = prime.to_u64() else {
                return Ok(BatchResult::Unresolved);
            };
            if !prime64_reference(&prime)
                || !(1..=8 * crypto_bigint::Word::BITS).contains(&exponent)
            {
                return Err("invalid proved factor from native sieve cofactorizer".into());
            }
            product *= prime.pow(exponent);
            factors.push((value, exponent));
        }
        if product != number {
            return Err("sieve cofactor product mismatch".into());
        }
        Ok(BatchResult::Complete(factors))
    }
}
struct Engine {
    work: Work,
    rng: SplitMix64,
    small: Arc<[u32]>,
    proofs: BTreeMap<BigUint, Proof>,
    splits: BTreeMap<BigUint, BigUint>,
    method: Method,
    ecm: Arc<ecm::Plan>,
}
impl Engine {
    fn certify(&mut self, n: &BigUint, depth: u32) -> Verdict {
        if self.proofs.contains_key(n) {
            return Verdict::Prime;
        }
        if self.proofs.len() >= MAX_PROOFS {
            self.work.reason = Some("proof-limit");
            return Verdict::Unknown;
        }
        match screen(n, &mut self.work) {
            Some(false) => return Verdict::Composite,
            None => return Verdict::Unknown,
            Some(true) => {}
        }
        if n.bits() <= 64 {
            self.proofs.insert(n.clone(), Proof::DeterministicMr64);
            return Verdict::Prime;
        }
        if depth >= 24 {
            return Verdict::Unknown;
        }
        let partial = self.factor(vec![n - 1u32], Some(n), depth + 1);
        if !partial.enough(Some(n)) {
            return Verdict::Unknown;
        }
        let mut divisors = Vec::new();
        for (q, exponent) in partial.factors {
            let mut witness = None;
            for a in 2..=64 {
                match arithmetic!(n, witness, &q, a, &mut self.work) {
                    Some((true, _)) => {
                        witness = Some(a);
                        break;
                    }
                    Some((_, true)) => return Verdict::Composite,
                    None => return Verdict::Unknown,
                    _ => {}
                }
            }
            let Some(witness) = witness else {
                return Verdict::Unknown;
            };
            divisors.push(Divisor {
                prime: q.to_str_radix(10),
                exponent,
                witness: witness.to_string(),
            });
        }
        if self.proofs.len() >= MAX_PROOFS {
            return Verdict::Unknown;
        }
        self.proofs
            .insert(n.clone(), Proof::Pocklington { divisors });
        Verdict::Prime
    }
    fn factor(&mut self, pending: Vec<BigUint>, target: Option<&BigUint>, depth: u32) -> Partial {
        let mut result = Partial::new(pending);
        let mut deferred = Vec::new();
        while let Some(mut n) = result.pending.pop() {
            if n.is_one() {
                continue;
            }
            if result.enough(target) || !self.work.check() {
                result.pending.push(n);
                break;
            }
            if self.proofs.contains_key(&n) {
                result.record(&n);
                continue;
            }
            if let Some(divisor) = self.splits.get(&n) {
                result.pending.extend([&n / divisor, divisor.clone()]);
                continue;
            }
            for &q in self.small.iter() {
                if n.to_u64().is_some_and(|v| u64::from(q) * u64::from(q) > v) {
                    break;
                }
                if !self.work.take(1) {
                    break;
                }
                while (&n % q).is_zero() {
                    if !self.work.take(1) {
                        break;
                    }
                    let prime = BigUint::from(q);
                    if !self.proofs.contains_key(&prime) && self.proofs.len() >= MAX_PROOFS {
                        self.work.reason = Some("proof-limit");
                        break;
                    }
                    self.proofs
                        .entry(prime.clone())
                        .or_insert(Proof::DeterministicMr64);
                    result.record(&prime);
                    n /= q;
                    if n.is_one() || result.enough(target) {
                        break;
                    }
                }
                if n.is_one() || result.enough(target) || self.work.reason.is_some() {
                    break;
                }
            }
            if n.is_one() {
                continue;
            }
            if result.enough(target) || self.work.reason.is_some() {
                result.pending.push(n);
                break;
            }
            // Certified auxiliary factors from earlier proof attempts survive
            // resume and can be divided out before another expensive rho walk.
            let known: Vec<_> = self.proofs.keys().filter(|q| **q <= n).cloned().collect();
            for q in known {
                if !self.work.take(1) {
                    break;
                }
                while (&n % &q).is_zero() {
                    if !self.work.take(1) {
                        break;
                    }
                    result.record(&q);
                    n /= &q;
                    if n.is_one() || result.enough(target) {
                        break;
                    }
                }
                if n.is_one() || result.enough(target) || self.work.reason.is_some() {
                    break;
                }
            }
            if n.is_one() {
                continue;
            }
            if result.enough(target) || self.work.reason.is_some() {
                result.pending.push(n);
                break;
            }
            if !self.work.take(1) {
                result.pending.push(n);
                break;
            }
            let root = n.sqrt();
            if &root * &root == n {
                result.pending.extend([root.clone(), root]);
                continue;
            }
            match self.certify(&n, depth) {
                Verdict::Prime => result.record(&n),
                Verdict::Unknown => deferred.push(n),
                Verdict::Composite => {
                    // A sieve residue is odd, but recursive n-1 certification
                    // can introduce even auxiliary integers when trial primes
                    // are omitted. Never construct a Montgomery field for them.
                    let divisor = if !n.bit(0) {
                        Some(BigUint::from(2u32))
                    } else {
                        arithmetic!(
                            &n,
                            find_factor,
                            self.method,
                            &self.ecm,
                            &mut self.rng,
                            &mut self.work
                        )
                    };
                    if let Some(divisor) = divisor {
                        if divisor > BigUint::one() && divisor < n && (&n % &divisor).is_zero() {
                            if self.splits.len() >= MAX_SPLITS {
                                self.work.reason = Some("split-limit");
                                deferred.push(n);
                                break;
                            }
                            self.splits.insert(n.clone(), divisor.clone());
                            result.pending.push(&n / &divisor);
                            result.pending.push(divisor);
                        } else {
                            deferred.push(n);
                        }
                    } else {
                        deferred.push(n);
                    }
                }
            }
        }
        result.pending.extend(deferred);
        result.pending.sort();
        result
    }
}

pub(super) fn prime64_reference(n: &BigUint) -> bool {
    if n.bits() > 64 || *n < BigUint::from(2u32) {
        return false;
    }
    if *n == BigUint::from(2u32) {
        return true;
    }
    if !n.bit(0) {
        return false;
    }
    let n1 = n - 1u32;
    let s = n1.trailing_zeros().unwrap();
    let d = &n1 >> s as usize;
    for a in MR64 {
        let a = BigUint::from(a) % n;
        if a.is_zero() {
            continue;
        }
        let mut x = a.modpow(&d, n);
        if x.is_one() || x == n1 {
            continue;
        }
        let mut accepted = false;
        for _ in 1..s {
            x = &x * &x % n;
            if x == n1 {
                accepted = true;
                break;
            }
        }
        if !accepted {
            return false;
        }
    }
    true
}
fn bounded_product(
    mut product: BigUint,
    q: &BigUint,
    exponent: u32,
    limit: &BigUint,
) -> Result<BigUint> {
    if !(1..=256).contains(&exponent) || *q < BigUint::from(2u32) {
        return Err("invalid factor exponent or prime".into());
    }
    for _ in 0..exponent {
        product *= q;
        if &product > limit {
            return Err("factor product exceeds its claimed number".into());
        }
    }
    Ok(product)
}
impl Certificate {
    fn verify(&self) -> Result<BTreeMap<BigUint, Proof>> {
        if self.schema != SCHEMA
            || self.prime_proofs.len() > MAX_PROOFS
            || self.splits.len() > MAX_SPLITS
            || self.factors.len() > 256
            || self.unresolved.len() > 256
        {
            return Err("cofactor schema or structural limit mismatch".into());
        }
        let number = integer(&self.number)?;
        let mut proofs = BTreeMap::new();
        let mut previous = BigUint::zero();
        for entry in &self.prime_proofs {
            let n = integer(&entry.number)?;
            if n <= previous {
                return Err("prime proofs must be unique and numerically sorted".into());
            }
            previous = n.clone();
            match &entry.proof {
                Proof::DeterministicMr64 => {
                    if !prime64_reference(&n) {
                        return Err("invalid deterministic 64-bit prime proof".into());
                    }
                }
                Proof::Pocklington { divisors } => {
                    if n.bits() <= 64 || divisors.is_empty() || divisors.len() > 256 {
                        return Err("invalid Pocklington proof dimensions".into());
                    }
                    let n1 = &n - 1u32;
                    let mut f = BigUint::one();
                    let mut last = BigUint::zero();
                    for divisor in divisors {
                        let q = integer(&divisor.prime)?;
                        if q <= last || !proofs.contains_key(&q) {
                            return Err(
                                "Pocklington divisor is unproved, duplicated or out of order"
                                    .into(),
                            );
                        }
                        last = q.clone();
                        f = bounded_product(f, &q, divisor.exponent, &n1)?;
                    }
                    if &n1 % &f != BigUint::zero() || &f * &f <= n {
                        return Err(
                            "Pocklington factored part does not divide n-1 or exceed sqrt(n)"
                                .into(),
                        );
                    }
                    for divisor in divisors {
                        let q = integer(&divisor.prime)?;
                        let a = integer(&divisor.witness)?;
                        if a < BigUint::from(2u32)
                            || a >= n1
                            || a.modpow(&n1, &n) != BigUint::one()
                            || !gcd((a.modpow(&(&n1 / &q), &n) + &n - 1u32) % &n, n.clone())
                                .is_one()
                        {
                            return Err("Pocklington witness failed".into());
                        }
                    }
                }
            }
            proofs.insert(n, entry.proof.clone());
        }
        let mut previous = BigUint::zero();
        for split in &self.splits {
            let n = integer(&split.number)?;
            let d = integer(&split.divisor)?;
            if n <= previous || d <= BigUint::one() || d >= n || &n % &d != BigUint::zero() {
                return Err("invalid, duplicate or unordered saved split".into());
            }
            previous = n;
        }
        let mut product = BigUint::one();
        let mut last = BigUint::zero();
        for factor in &self.factors {
            let q = integer(&factor.prime)?;
            if q <= last || !proofs.contains_key(&q) {
                return Err("unproved, duplicate or unordered factor".into());
            }
            last = q.clone();
            product = bounded_product(product, &q, factor.exponent, &number)?;
        }
        let mut remainder = BigUint::one();
        let mut last = BigUint::zero();
        for text in &self.unresolved {
            let n = integer(text)?;
            if n.is_one() || n < last {
                return Err("invalid or unordered unresolved pieces".into());
            }
            last = n.clone();
            remainder *= n;
            if remainder > number {
                return Err("unresolved product exceeds input".into());
            }
        }
        if remainder != integer(&self.remainder)?
            || &product * &remainder != number
            || self.complete != remainder.is_one()
        {
            return Err("factorization product or completeness mismatch".into());
        }
        Ok(proofs)
    }
}
fn read(path: &Path) -> Result<Certificate> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("cofactor certificate exceeds 1 MiB".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}
pub(super) fn run(args: Args) -> Result<()> {
    let ecm = ecm::Plan::new(args.ecm_b1, args.ecm_b2, args.ecm_curves)?;
    if args.out.try_exists()? {
        return Err("cofactor certificate already exists; refusing overwrite".into());
    }
    let (number, accumulated, pending, proofs, splits, seed) = if let Some(path) = args.resume {
        let previous = read(&path)?;
        let proofs = previous.verify()?;
        let factors = previous
            .factors
            .iter()
            .map(|f| Ok((integer(&f.prime)?, f.exponent)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let pending = previous
            .unresolved
            .iter()
            .map(|s| integer(s))
            .collect::<Result<Vec<_>>>()?;
        (
            integer(&previous.number)?,
            factors,
            pending,
            proofs,
            previous
                .splits
                .iter()
                .map(|s| Ok((integer(&s.number)?, integer(&s.divisor)?)))
                .collect::<Result<BTreeMap<_, _>>>()?,
            previous.next_seed,
        )
    } else {
        let number = integer(
            args.number
                .as_deref()
                .ok_or("number or resume is required")?,
        )?;
        (
            number.clone(),
            BTreeMap::new(),
            vec![number],
            BTreeMap::new(),
            BTreeMap::new(),
            args.seed,
        )
    };
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let engine = Engine {
        work: Work::new(args.work, args.seconds, stop),
        rng: SplitMix64::new(seed),
        small: super::factor_base::primes(args.trial_bound)?.into(),
        proofs,
        splits,
        method: args.method,
        ecm: Arc::new(ecm),
    };
    let certificate = calculate(number, accumulated, pending, engine)?;
    crate::save_new(&args.out, &certificate)?;
    println!(
        "{}",
        serde_json::json!({"complete":certificate.complete,"proved_factors":certificate.factors.len(),"unresolved_pieces":certificate.unresolved.len(),"work_used":certificate.work_used,"stop_reason":certificate.stop_reason})
    );
    Ok(())
}
fn calculate(
    number: BigUint,
    mut accumulated: BTreeMap<BigUint, u32>,
    pending: Vec<BigUint>,
    mut engine: Engine,
) -> Result<Certificate> {
    let partial = engine.factor(pending, None, 0);
    for (q, e) in partial.factors {
        *accumulated.entry(q).or_default() += e;
    }
    let remainder = partial.pending.iter().fold(BigUint::one(), |a, b| a * b);
    let complete = remainder.is_one();
    let certificate = Certificate {
        schema: SCHEMA.into(),
        number: number.to_str_radix(10),
        factors: accumulated
            .into_iter()
            .map(|(q, exponent)| Factor {
                prime: q.to_str_radix(10),
                exponent,
            })
            .collect(),
        unresolved: partial.pending.iter().map(|n| n.to_str_radix(10)).collect(),
        remainder: remainder.to_str_radix(10),
        prime_proofs: engine
            .proofs
            .into_iter()
            .map(|(n, proof)| PrimeProof {
                number: n.to_str_radix(10),
                proof,
            })
            .collect(),
        splits: engine
            .splits
            .into_iter()
            .map(|(n, d)| Split {
                number: n.to_str_radix(10),
                divisor: d.to_str_radix(10),
            })
            .collect(),
        complete,
        stop_reason: if complete {
            "complete"
        } else {
            engine.work.reason.unwrap_or("unresolved")
        }
        .into(),
        work_used: engine.work.used,
        next_seed: engine.rng.next_u64(),
    };
    certificate.verify()?;
    if serde_json::to_vec_pretty(&certificate)?.len() + 1 > MAX_BYTES as usize {
        return Err("generated cofactor proof exceeds 1 MiB".into());
    }
    Ok(certificate)
}
pub(super) fn verify_file(path: &Path) -> Result<()> {
    let certificate = read(path)?;
    certificate.verify()?;
    println!(
        "Valid proved factors and exact remainder; complete: {}",
        certificate.complete
    );
    Ok(())
}

#[cfg(test)]
mod tests;
