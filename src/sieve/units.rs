//! Compact rank-one unit witnesses. Continued fractions supply exact Pell
//! identities, while convergents are kept only modulo ell², never expanded.
//! This is a bounded reference route, not scalable unit infrastructure for NFS.
pub(super) mod relation;
use super::{
    polynomial::{self, Certificate as Polynomial},
    schirokauer::Evaluator,
};
use crate::{
    fixed::{self, Field},
    general::Group,
    Result,
};
use crypto_bigint::Uint;
use ecdlp_core::curves::CurveId;
use num_bigint::{BigInt, BigUint};
use num_traits::{One, ToPrimitive};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
const SCHEMA: &str = "ecdlp-participant/sieve-unit-maps/v1";
const METHOD: &str = "phi8-pell-continued-fraction/v1";
const MAX_STEPS: u64 = 100_000_000;
pub(super) struct Args {
    pub polynomial: Option<PathBuf>,
    pub resume: Option<PathBuf>,
    pub out: PathBuf,
    pub work: u64,
    pub seconds: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    m: String,
    d: String,
    a: String,
    // Normal (not Montgomery) reduced hex residues p[n],p[n-1],q[n],q[n-1].
    convergents: [String; 4],
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitMap {
    full_vector: Vec<String>,
    projection: Option<usize>,
    inverse_image: Option<String>,
}
impl UnitMap {
    fn new(full_vector: Vec<String>, order: &BigUint) -> Result<Self> {
        let projection = full_vector.iter().position(|s| s != "0");
        let inverse_image = if let Some(i) = projection {
            Some(
                super::number(&full_vector[i], order)?
                    .modinv(order)
                    .ok_or("noninvertible unit-map image")?
                    .to_str_radix(16),
            )
        } else {
            None
        };
        Ok(Self {
            full_vector,
            projection,
            inverse_image,
        })
    }
    fn apply(&self, vector: &[String], order: &BigUint) -> Result<String> {
        let index = self
            .projection
            .ok_or("unit-map projection is not certified")?;
        let inverse = super::number(
            self.inverse_image
                .as_deref()
                .ok_or("missing unit-map inverse")?,
            order,
        )?;
        let value = super::number(
            vector.get(index).ok_or("unit-map vector is too short")?,
            order,
        )?;
        Ok((value * inverse % order).to_str_radix(16))
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Certificate {
    schema: String,
    method: String,
    polynomial_sha256: String,
    polynomial: Polynomial,
    steps: u64,
    state: State,
    period_complete: bool,
    quadratic_norm: Option<i32>,
    // These represent the Pell unit modulo ell², not its full integer expansion.
    quadratic_residue_coefficients: Option<[String; 2]>,
    quartic: UnitMap,
    quadratic: Option<UnitMap>,
    complete: bool,
    stop_reason: String,
}
/// Untagged serialization preserves every byte of legacy Pell witness objects.
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Witness {
    Pell(Box<Certificate>),
    Relation(Box<relation::Certificate>),
}
impl From<Certificate> for Witness {
    fn from(proof: Certificate) -> Self {
        Self::Pell(Box::new(proof))
    }
}
impl Witness {
    pub(super) fn polynomial(&self) -> &Polynomial {
        match self {
            Self::Pell(p) => p.polynomial(),
            Self::Relation(p) => p.polynomial(),
        }
    }
    pub(super) fn into_anti(self, control: Option<&super::linear::Control>) -> Result<AntiUnits> {
        if let Some(control) = control {
            control.check()?;
        }
        let answer = match self {
            Self::Pell(p) => (*p).into_anti(control),
            Self::Relation(p) => {
                if let Some(control) = control {
                    p.verify_for_use_controlled(control)?;
                } else {
                    p.verify_for_use()?;
                }
                let polynomial = p.polynomial();
                let fields = polynomial.polynomials()?;
                let epsilon = [1.into(), 1.into(), 0.into(), (-1).into()];
                if polynomial::resultant(&fields[0], &epsilon)? != BigInt::one() {
                    return Err("quartic normalization element is not a unit".into());
                }
                let quartic = Evaluator::new(polynomial)?.side_vector(0, &epsilon)?;
                let quadratic = p.full_vector().to_vec();
                anti(Self::Relation(p), [quartic, quadratic])
            }
        }?;
        if let Some(control) = control {
            control.check()?;
        }
        Ok(answer)
    }
    pub(super) fn quadratic_field_image(
        &self,
        control: Option<&super::linear::Control>,
    ) -> Result<crate::pairing::Fp2> {
        match self {
            Self::Pell(p) => p.quadratic_field_image(control),
            Self::Relation(p) => p.field_image(control),
        }
    }
}
/// A separate Frobenius eigenprojection derived from the certified full unit
/// images. The legacy first-coordinate projections are not silently changed.
pub(super) struct AntiUnits {
    pub proof: Witness,
    pub order: BigUint,
    inverse: [BigUint; 2],
    pub alpha: BigUint,
}
impl Certificate {
    pub(super) fn quadratic_field_image(
        &self,
        control: Option<&super::linear::Control>,
    ) -> Result<crate::pairing::Fp2> {
        let mut plan = self.verify_inner(control)?;
        if !self.complete {
            return Err("field image requires a complete unit witness".into());
        }
        let group = crate::pairing::Supersingular::new(
            CurveId::from_str(self.polynomial.curve()).ok_or("unknown unit field")?,
        )?;
        // Replay the global witness modulo p. Its saved residues modulo ell^2
        // are insufficient to evaluate the unit in the finite field.
        plan.modulus = group.p.clone();
        let (state, steps, complete) = walk_checked(&plan, &plan.initial(), self.steps, control)?;
        if !complete || steps != self.steps {
            return Err("incomplete field-unit replay".into());
        }
        let x = super::number(&state.convergents[0], &group.p)?;
        let y = super::number(&state.convergents[2], &group.p)?;
        let m = BigInt::from(group.p.clone());
        let reduce = |v: BigInt| ((v % &m + &m) % &m).to_biguint().unwrap();
        let constant = reduce(BigInt::from(x) + &plan.u * BigInt::from(y.clone()));
        let linear = reduce(BigInt::from(2) * &plan.v * BigInt::from(y));
        let alpha = self.polynomial.pairing_root()?;
        let image = crate::pairing::Fp2 {
            re: (constant + &linear * &alpha.re) % &group.p,
            im: linear * &alpha.im % &group.p,
        };
        let norm = (&image.re * &image.re + &image.im * &image.im) % &group.p;
        let expected = if self.quadratic_norm == Some(1) {
            BigUint::one()
        } else {
            &group.p - 1u32
        };
        if norm != expected {
            return Err("quadratic unit field norm mismatch".into());
        }
        if let Some(control) = control {
            control.check()?;
        }
        Ok(image)
    }
    pub(super) fn into_anti(self, control: Option<&super::linear::Control>) -> Result<AntiUnits> {
        self.verify_inner(control)?;
        if !self.complete {
            return Err("logarithm equations require both certified unit maps".into());
        }
        let full = [
            self.quartic.full_vector.clone(),
            self.quadratic
                .as_ref()
                .ok_or("missing quadratic unit")?
                .full_vector
                .clone(),
        ];
        anti(Witness::Pell(Box::new(self)), full)
    }
    pub(super) fn polynomial(&self) -> &Polynomial {
        &self.polynomial
    }
}
fn anti(proof: Witness, full: [Vec<String>; 2]) -> Result<AntiUnits> {
    let polynomial = proof.polynomial();
    let order =
        Group::for_curve(CurveId::from_str(polynomial.curve()).ok_or("unknown unit field")?)
            .order();
    let maps = Evaluator::new(polynomial)?;
    let raw = AntiUnits::raw(full.each_ref(), &order)?;
    let inverse = [
        raw[0]
            .modinv(&order)
            .ok_or("zero quartic Frobenius unit image")?,
        raw[1]
            .modinv(&order)
            .ok_or("zero quadratic Frobenius unit image")?,
    ];
    let alpha_full = maps.side_vector(1, &[0.into(), 1.into()])?;
    let alpha = super::number(&alpha_full[1], &order)? * &inverse[1] % &order;
    Ok(AntiUnits {
        proof,
        order,
        inverse,
        alpha,
    })
}
impl AntiUnits {
    pub(super) fn project_side(&self, side: usize, vector: &[String]) -> Result<BigUint> {
        let raw = match side {
            0 if vector.len() == 4 => {
                (super::number(&vector[1], &self.order)? + &self.order
                    - super::number(&vector[3], &self.order)?)
                    % &self.order
            }
            1 if vector.len() == 2 => super::number(&vector[1], &self.order)?,
            _ => return Err("invalid Frobenius projection side or dimensions".into()),
        };
        Ok(raw * &self.inverse[side] % &self.order)
    }
    fn raw(vectors: [&Vec<String>; 2], order: &BigUint) -> Result<[BigUint; 2]> {
        if vectors[0].len() != 4 || vectors[1].len() != 2 {
            return Err("invalid full-map dimensions".into());
        }
        Ok([
            (super::number(&vectors[0][1], order)? + order - super::number(&vectors[0][3], order)?)
                % order,
            super::number(&vectors[1][1], order)?,
        ])
    }
    pub(super) fn project(&self, vectors: &[Vec<String>; 2]) -> Result<[BigUint; 2]> {
        let raw = Self::raw(vectors.each_ref(), &self.order)?;
        Ok(std::array::from_fn(|i| {
            &raw[i] * &self.inverse[i] % &self.order
        }))
    }
}
struct Plan {
    d: u128,
    root: u128,
    u: BigInt,
    v: BigInt,
    order: BigUint,
    modulus: BigUint,
    maps: Evaluator,
}
impl Plan {
    fn new(polynomial: &Polynomial) -> Result<Self> {
        let fields = polynomial.polynomials()?;
        let g = &fields[1];
        let disc = &g[1] * &g[1] - BigInt::from(4) * &g[0] * &g[2];
        let d = disc
            .to_u128()
            .filter(|&x| x > 1)
            .ok_or("unit witness requires a positive 128-bit quadratic discriminant")?;
        let root = BigUint::from(d).sqrt().to_u128().unwrap();
        if root * root == d {
            return Err("unit witness requires a nonsquare discriminant".into());
        }
        let order = Group::for_curve(
            CurveId::from_str(polynomial.curve()).ok_or("unknown unit-map curve")?,
        )
        .order();
        let modulus = &order * &order;
        let maps = Evaluator::new(polynomial)?; // Also proves ranks, unramified ell and class-number coprimality.
        let quartic_unit = [1.into(), 1.into(), 0.into(), (-1).into()];
        if polynomial::resultant(&fields[0], &quartic_unit)? != BigInt::one() {
            return Err("quartic unit does not have norm one".into());
        }
        Ok(Self {
            d,
            root,
            u: g[1].clone(),
            v: g[2].clone(),
            order,
            modulus,
            maps,
        })
    }
    fn initial(&self) -> State {
        State {
            m: "0".into(),
            d: "1".into(),
            a: self.root.to_string(),
            convergents: ["1".into(), "0".into(), "0".into(), "1".into()],
        }
    }
    fn maps(
        &self,
        state: &State,
        period_complete: bool,
    ) -> Result<(UnitMap, Option<[String; 2]>, Option<UnitMap>)> {
        let quartic = UnitMap::new(
            self.maps
                .side_vector(0, &[1.into(), 1.into(), 0.into(), (-1).into()])?,
            &self.order,
        )?;
        if !period_complete {
            return Ok((quartic, None, None));
        }
        let p = super::number(&state.convergents[0], &self.modulus)?;
        let q = super::number(&state.convergents[2], &self.modulus)?;
        let m = BigInt::from(self.modulus.clone());
        let reduce = |n: BigInt| ((n % &m + &m) % &m).to_biguint().unwrap();
        let coefficients = [
            reduce(BigInt::from(p) + &self.u * BigInt::from(q.clone())),
            reduce(BigInt::from(2) * &self.v * BigInt::from(q)),
        ];
        let input = coefficients.clone().map(BigInt::from);
        let quadratic = UnitMap::new(self.maps.side_vector(1, &input)?, &self.order)?;
        Ok((
            quartic,
            Some(coefficients.map(|x| x.to_str_radix(16))),
            Some(quadratic),
        ))
    }
}
struct Control {
    deadline: Instant,
    stop: Arc<AtomicBool>,
    reason: Option<&'static str>,
}
impl Control {
    fn check(&mut self) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            self.reason = Some("interrupted");
        } else if Instant::now() >= self.deadline {
            self.reason = Some("time-limit");
        }
        self.reason.is_none()
    }
}
struct Walk<const L: usize> {
    m: u128,
    d: u128,
    a: u128,
    values: [Uint<L>; 4],
    steps: u64,
}
fn scalar_add<const L: usize>(
    f: &Field<L>,
    mut x: Uint<L>,
    mut a: u128,
    mut out: Uint<L>,
) -> Uint<L> {
    // Addition works for normal residues too. No allocation or conversion of
    // each partial quotient to a big integer or Montgomery representation.
    if a == 1 {
        return f.add(x, out);
    }
    while a != 0 {
        if a & 1 != 0 {
            out = f.add(out, x);
        }
        a >>= 1;
        if a != 0 {
            x = f.add(x, x);
        }
    }
    out
}
impl<const L: usize> Walk<L> {
    fn from_state(plan: &Plan, state: &State, steps: u64) -> Result<Self> {
        let decimal = |s: &str| -> Result<u128> {
            polynomial::integer(s)?
                .to_u128()
                .ok_or_else(|| "invalid nonnegative continued-fraction state".into())
        };
        let mut values = [Uint::ZERO; 4];
        for (i, s) in state.convergents.iter().enumerate() {
            values[i] = fixed::uint(&super::number(s, &plan.modulus)?);
        }
        Ok(Self {
            m: decimal(&state.m)?,
            d: decimal(&state.d)?,
            a: decimal(&state.a)?,
            values,
            steps,
        })
    }
    fn step(&mut self, plan: &Plan, f: &Field<L>) -> Result<()> {
        let m = self
            .d
            .checked_mul(self.a)
            .and_then(|n| n.checked_sub(self.m))
            .ok_or("continued-fraction state overflow")?;
        if m > plan.root || self.d == 0 {
            return Err("continued-fraction state invariant failed".into());
        }
        let numerator = plan.d - m * m;
        if !numerator.is_multiple_of(self.d) {
            return Err("nonexact continued-fraction division".into());
        }
        let d = numerator / self.d;
        if d == 0 {
            return Err("zero continued-fraction denominator".into());
        }
        let a = (plan.root + m) / d;
        let p = scalar_add(f, self.values[0], self.a, self.values[1]);
        let q = scalar_add(f, self.values[2], self.a, self.values[3]);
        self.values = [p, self.values[0], q, self.values[2]];
        (self.m, self.d, self.a) = (m, d, a);
        self.steps += 1;
        Ok(())
    }
    fn state(&self) -> State {
        State {
            m: self.m.to_string(),
            d: self.d.to_string(),
            a: self.a.to_string(),
            convergents: self.values.map(|v| fixed::integer(v).to_str_radix(16)),
        }
    }
    fn period_complete(&self) -> bool {
        self.steps != 0 && self.d == 1
    }
}
fn walk_width<const L: usize>(
    plan: &Plan,
    state: &State,
    steps: u64,
    target: u64,
    mut control: Option<&mut Control>,
) -> Result<(State, u64, bool)> {
    let f = Field::<L>::new(&plan.modulus);
    let mut walk = Walk::from_state(plan, state, steps)?;
    if let Some(c) = control.as_deref_mut() {
        c.check();
    }
    while walk.steps < target && !walk.period_complete() {
        if walk.steps % 1024 == 0 && control.as_deref_mut().is_some_and(|c| !c.check()) {
            break;
        }
        if control.as_ref().is_some_and(|c| c.reason.is_some()) {
            break;
        }
        walk.step(plan, &f)?;
    }
    Ok((walk.state(), walk.steps, walk.period_complete()))
}
fn walk(
    plan: &Plan,
    state: &State,
    steps: u64,
    target: u64,
    control: Option<&mut Control>,
) -> Result<(State, u64, bool)> {
    match plan
        .modulus
        .bits()
        .div_ceil(u64::from(crypto_bigint::Word::BITS))
    {
        1 => walk_width::<1>(plan, state, steps, target, control),
        2 => walk_width::<2>(plan, state, steps, target, control),
        4 => walk_width::<4>(plan, state, steps, target, control),
        _ => Err("unsupported unit-map modular width".into()),
    }
}
fn walk_checked(
    plan: &Plan,
    state: &State,
    target: u64,
    control: Option<&super::linear::Control>,
) -> Result<(State, u64, bool)> {
    if let Some(control) = control {
        control.check()?;
    }
    let mut bridge = control.map(|c| Control {
        deadline: c.deadline(),
        stop: c.stop_flag(),
        reason: None,
    });
    let result = walk(plan, state, 0, target, bridge.as_mut())?;
    if let Some(control) = control {
        control.check()?;
    }
    Ok(result)
}
impl Certificate {
    fn verify(&self) -> Result<Plan> {
        self.verify_inner(None)
    }
    fn verify_inner(&self, control: Option<&super::linear::Control>) -> Result<Plan> {
        if let Some(control) = control {
            control.check()?;
        }
        if self.schema != SCHEMA
            || self.method != METHOD
            || self.steps > MAX_STEPS
            || self.polynomial_sha256 != self.polynomial.digest()?
        {
            return Err("unit-map schema, method, steps or polynomial identity mismatch".into());
        }
        let plan = Plan::new(&self.polynomial)?;
        // Verification starts at the exact initial state. A forged prefix or
        // inflated period count is never trusted as a valid Pell identity.
        let (state, steps, period_complete) =
            walk_checked(&plan, &plan.initial(), self.steps, control)?;
        if state != self.state || steps != self.steps || period_complete != self.period_complete {
            return Err("continued-fraction prefix or first period mismatch".into());
        }
        let (quartic, coefficients, quadratic) = plan.maps(&state, period_complete)?;
        let norm = period_complete.then_some(if steps & 1 == 0 { 1 } else { -1 });
        if let Some(sign) = norm {
            // Additional independent BigUint modular check; the exact global
            // norm follows from the replayed continued-fraction identity.
            let p = super::number(&state.convergents[0], &plan.modulus)?;
            let q = super::number(&state.convergents[2], &plan.modulus)?;
            let n = (&p * &p + &plan.modulus - ((BigUint::from(plan.d) * &q * &q) % &plan.modulus))
                % &plan.modulus;
            if n != if sign == 1 {
                BigUint::one()
            } else {
                &plan.modulus - 1u32
            } {
                return Err("Pell norm residue mismatch".into());
            }
        }
        let complete = quartic.projection.is_some()
            && quadratic.as_ref().is_some_and(|m| m.projection.is_some());
        if self.quartic != quartic
            || self.quadratic != quadratic
            || self.quadratic_residue_coefficients != coefficients
            || self.quadratic_norm != norm
            || self.complete != complete
        {
            return Err("unit map, rank projection, norm or completeness mismatch".into());
        }
        let reason_valid = if period_complete {
            self.stop_reason
                == if complete {
                    "complete"
                } else {
                    "zero-unit-map"
                }
        } else {
            matches!(
                self.stop_reason.as_str(),
                "work-limit" | "time-limit" | "interrupted" | "total-limit"
            )
        };
        if !reason_valid {
            return Err("invalid unit-map stop reason".into());
        }
        if let Some(control) = control {
            control.check()?;
        }
        Ok(plan)
    }
    fn status(&self) -> serde_json::Value {
        serde_json::json!({"curve":self.polynomial.curve(),"steps":self.steps,"period_complete":self.period_complete,"unit_maps_certified":self.complete,"projections":[self.quartic.projection,self.quadratic.as_ref().and_then(|m|m.projection)],"stop_reason":self.stop_reason,"complete_nfs":false})
    }
}
pub(super) fn run(args: Args) -> Result<()> {
    if args.out.try_exists()? {
        return Err("unit-map output already exists; refusing overwrite".into());
    }
    let (polynomial, initial, steps) = if let Some(path) = &args.resume {
        if args.polynomial.is_some() {
            return Err("resume cannot replace its polynomial".into());
        }
        let cert: Certificate = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
        cert.verify()?;
        (cert.polynomial, cert.state, cert.steps)
    } else {
        let polynomial = Polynomial::load(
            args.polynomial
                .as_deref()
                .ok_or("unit maps require --polynomial or --resume")?,
        )?;
        let plan = Plan::new(&polynomial)?;
        let initial = plan.initial();
        (polynomial, initial, 0)
    };
    let plan = Plan::new(&polynomial)?;
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let mut control = Control {
        deadline: Instant::now() + Duration::from_secs(args.seconds),
        stop,
        reason: None,
    };
    let target = MAX_STEPS.min(steps.saturating_add(args.work));
    let (state, steps, period_complete) = walk(&plan, &initial, steps, target, Some(&mut control))?;
    let (quartic, coefficients, quadratic) = plan.maps(&state, period_complete)?;
    let complete =
        quartic.projection.is_some() && quadratic.as_ref().is_some_and(|m| m.projection.is_some());
    let reason = if period_complete {
        if complete {
            "complete"
        } else {
            "zero-unit-map"
        }
    } else {
        control.reason.unwrap_or(if steps == MAX_STEPS {
            "total-limit"
        } else {
            "work-limit"
        })
    };
    let certificate = Certificate {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        polynomial_sha256: polynomial.digest()?,
        polynomial,
        steps,
        state,
        period_complete,
        quadratic_norm: period_complete.then_some(if steps & 1 == 0 { 1 } else { -1 }),
        quadratic_residue_coefficients: coefficients,
        quartic,
        quadratic,
        complete,
        stop_reason: reason.into(),
    };
    certificate.verify()?;
    crate::save_new(&args.out, &certificate)?;
    println!("{}", certificate.status());
    Ok(())
}
pub(super) fn verify_file(path: &Path) -> Result<()> {
    let certificate: Certificate = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
    certificate.verify()?;
    println!("{}", certificate.status());
    Ok(())
}
const PROJECTED: &str = "ecdlp-participant/sieve-projected-maps/v1";
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Projected {
    schema: String,
    unit_maps: Certificate,
    coefficients: Vec<String>,
    full_vectors: [Vec<String>; 2],
    projected: [String; 2],
}
fn input(coefficients: &[String]) -> Result<Vec<BigInt>> {
    if coefficients.is_empty() || coefficients.len() > 7 {
        return Err("projected map input requires 1–7 coefficients".into());
    }
    coefficients
        .iter()
        .map(|s| polynomial::integer(s))
        .collect()
}
fn project(
    certificate: &Certificate,
    plan: &Plan,
    input: &[BigInt],
) -> Result<([Vec<String>; 2], [String; 2])> {
    if !certificate.complete {
        return Err("both unit-map projections must be certified before use".into());
    }
    let vectors = [
        plan.maps.side_vector(0, input)?,
        plan.maps.side_vector(1, input)?,
    ];
    let projected = [
        certificate.quartic.apply(&vectors[0], &plan.order)?,
        certificate
            .quadratic
            .as_ref()
            .ok_or("missing quadratic unit map")?
            .apply(&vectors[1], &plan.order)?,
    ];
    Ok((vectors, projected))
}
impl Projected {
    fn verify(&self) -> Result<()> {
        if self.schema != PROJECTED {
            return Err("invalid projected-map schema".into());
        }
        let plan = self.unit_maps.verify()?;
        let (vectors, projected) = project(&self.unit_maps, &plan, &input(&self.coefficients)?)?;
        if vectors != self.full_vectors || projected != self.projected {
            return Err("projected or full map mismatch".into());
        }
        Ok(())
    }
    fn status(&self) -> serde_json::Value {
        serde_json::json!({"curve":self.unit_maps.polynomial.curve(),"normalized_unit_maps":self.projected,"complete_nfs":false})
    }
}
pub(super) fn project_file(unit_maps: &Path, coefficients: Vec<String>, out: &Path) -> Result<()> {
    if out.try_exists()? {
        return Err("projected-map output already exists; refusing overwrite".into());
    }
    let certificate: Certificate =
        serde_json::from_str(&crate::protocol::read_bounded(unit_maps)?)?;
    let plan = certificate.verify()?;
    let (full_vectors, projected) = project(&certificate, &plan, &input(&coefficients)?)?;
    let projected = Projected {
        schema: PROJECTED.into(),
        unit_maps: certificate,
        coefficients,
        full_vectors,
        projected,
    };
    crate::save_new(out, &projected)?;
    println!("{}", projected.status());
    Ok(())
}
pub(super) fn verify_projected_file(path: &Path) -> Result<()> {
    let certificate: Projected = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
    certificate.verify()?;
    println!("{}", certificate.status());
    Ok(())
}
#[cfg(test)]
mod tests;
