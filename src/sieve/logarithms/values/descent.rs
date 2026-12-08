//! Bounded subfield-scaled splitting, with optional shared recursive ideal work.
use super::extension::recursive::forest::Forest;
use super::*;
use crate::sieve::{polynomial, schirokauer::Evaluator};
use ecdlp_core::rho::SplitMix64;
use num_traits::ToPrimitive;
use std::cell::RefCell;
pub(in crate::sieve::logarithms::values) mod cache;
pub(in crate::sieve) mod curve;

const SCHEMA: &str = "ecdlp-participant/sieve-field-logarithm/v1";
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    schema: String,
    polynomial: polynomial::Certificate,
    element: [String; 2],
    logarithm: String,
}
struct Runtime {
    group: Supersingular,
    alpha: Fp2,
    generator: Fp2,
    units: units::AntiUnits,
    evaluator: Evaluator,
    logs: BTreeMap<Column, BigUint>,
    primes: [Vec<u64>; 2],
    kappa: [BigUint; 2],
    quadratic: Vec<BigInt>,
    alpha_half: BigUint,
    exceptions: relations::exceptional::Rules,
    forest: Option<RefCell<Forest>>,
}
fn element(values: &[String; 2], p: &BigUint) -> Result<Fp2> {
    let value = Fp2 {
        re: crate::sieve::number(&values[0], p)?,
        im: crate::sieve::number(&values[1], p)?,
    };
    if value.re.is_zero() && value.im.is_zero() {
        return Err("a field logarithm requires a nonzero element".into());
    }
    Ok(value)
}
fn verify(proof: &Proof) -> Result<()> {
    if proof.schema != SCHEMA {
        return Err("unsupported individual field-logarithm schema".into());
    }
    let polynomial = &proof.polynomial;
    let group = Supersingular::new(
        CurveId::from_str(polynomial.curve()).ok_or("unknown individual-log curve")?,
    )?;
    let g = super::super::generator(polynomial, &group.n)?;
    let g = element(&g, &group.p)?;
    let input = element(&proof.element, &group.p)?;
    let value = crate::sieve::number(&proof.logarithm, &group.n)?;
    let h = (&group.p * &group.p - 1u32) / &group.n;
    if g.pow(&(&h * &value), &group.p) != input.pow(&h, &group.p) {
        return Err("individual logarithm fails exact finite-field exponentiation".into());
    }
    Ok(())
}
impl Runtime {
    fn register(primes: &mut [Vec<u64>; 2], column: &Column) {
        match column {
            Column::Ideal { side, prime, .. } => primes[*side].push(*prime),
            Column::QuadraticExceptional { prime } => primes[1].push(*prime),
            Column::QuadraticUnit {} => (),
        }
    }
    fn remember(
        &self,
        input: &Fp2,
        value: &BigUint,
        purpose: cache::Purpose,
        control: &linear::Control,
    ) -> Result<()> {
        if let Some(forest) = &self.forest {
            forest
                .try_borrow()
                .map_err(|_| "recursive workspace is already in use")?
                .remember_field(input, value, purpose, control)?;
        }
        Ok(())
    }
    fn configured(
        verified: Verified,
        path: Option<&Path>,
        directory: Option<&Path>,
        control: &linear::Control,
    ) -> Result<Self> {
        let verified = Arc::new(verified);
        let additions = path
            .map(|p| super::extension::additions(&verified, p, control))
            .transpose()?;
        let mut runtime = Self::new_inner(&verified, Some(control))?;
        if let Some(additions) = additions {
            for (column, value) in additions {
                if runtime.logs.contains_key(&column) {
                    return Err("descent extension overwrites a base logarithm".into());
                }
                Self::register(&mut runtime.primes, &column);
                runtime.logs.insert(column, value);
            }
        }
        if let Some(directory) = directory {
            let forest = Forest::open(verified, directory, control)?;
            for (column, value) in forest.logs() {
                if runtime.logs.get(column).is_some_and(|v| v != value) {
                    return Err("field workspace and supplied extension disagree".into());
                }
                Self::register(&mut runtime.primes, column);
            }
            runtime.forest = Some(RefCell::new(forest));
        }
        for primes in &mut runtime.primes {
            primes.sort_unstable();
            primes.dedup();
        }
        Ok(runtime)
    }
    #[cfg(test)]
    fn new(verified: &Verified) -> Result<Self> {
        Self::new_inner(verified, None)
    }
    fn new_inner(verified: &Verified, control: Option<&linear::Control>) -> Result<Self> {
        let context = &verified.context;
        let record = &verified.record;
        let units = context.unit_maps.clone().into_anti(control)?;
        let polynomial = units.proof.polynomial();
        let group = Supersingular::new(
            CurveId::from_str(polynomial.curve()).ok_or("unknown descent field")?,
        )?;
        let alpha = polynomial.pairing_root()?;
        let evaluator = Evaluator::new(polynomial)?;
        let generator = element(&record.field_generator, &group.p)?;
        let kappa = [
            crate::sieve::number(&record.quartic_unit_log, &group.n)?,
            crate::sieve::number(&record.quadratic_unit_log, &group.n)?,
        ];
        let alpha_half = &units.alpha
            * BigUint::from(2u32)
                .modinv(&group.n)
                .ok_or("even descent subgroup order")?
            % &group.n;
        let quadratic = polynomial.polynomials()?[1].clone();
        let exceptions = relations::exceptional::Rules::new(&quadratic)?;
        let mut primes = [Vec::new(), verified.exceptional_primes.clone()];
        let mut logs = BTreeMap::new();
        for (column, value) in context.columns.iter().cloned().zip(&record.values) {
            Self::register(&mut primes, &column);
            logs.insert(column, crate::sieve::number(value, &group.n)?);
        }
        for side in &mut primes {
            side.sort_unstable();
            side.dedup();
        }
        Ok(Self {
            group,
            alpha,
            generator,
            units,
            evaluator,
            logs,
            primes,
            kappa,
            quadratic,
            alpha_half,
            exceptions,
            forest: None,
        })
    }
    fn leaf(&self, lift: &[BigInt; 2], control: &linear::Control) -> Result<Option<BigUint>> {
        control.check()?;
        let (mut a, mut b) = (lift[0].magnitude().clone(), lift[1].magnitude().clone());
        while !b.is_zero() {
            (a, b) = (b.clone(), a % b);
        }
        if a.is_zero() || (&a % &self.group.p).is_zero() {
            return Err("zero finite-field descent lift".into());
        }
        // Rational scaling has zero ell-primary logarithm. Primitive positive-b
        // representatives let the same exceptional rules serve either sign.
        let scale = BigInt::from(a);
        let mut lift = [&lift[0] / &scale, &lift[1] / scale];
        if lift[1] < BigInt::zero() {
            lift = lift.map(|x| -x);
        }
        if lift[1].is_zero() {
            return Ok(Some(BigUint::zero()));
        }
        let norms = self.norms(&lift);
        let sides = if norms[1].bits() < norms[0].bits() {
            [1, 0]
        } else {
            [0, 1]
        };
        // Exhaust known-log routes first, before either side spends recursive
        // work or fills the durable forest's bounded job roster.
        for descend in [false, true] {
            if descend && self.forest.is_none() {
                break;
            }
            for side in sides {
                if let Some(value) =
                    self.leaf_side(side, &lift, norms[side].clone(), descend, control)?
                {
                    return Ok(Some(value));
                }
            }
        }
        Ok(None)
    }
    fn norms(&self, lift: &[BigInt; 2]) -> [BigUint; 2] {
        let a = lift[0].magnitude();
        let b = lift[1].magnitude();
        let quadratic = &self.quadratic[2] * &lift[0] * &lift[0]
            - &self.quadratic[1] * &lift[0] * &lift[1]
            + &self.quadratic[0] * &lift[1] * &lift[1];
        [a.pow(4) + b.pow(4), quadratic.magnitude().clone()]
    }
    fn factor_term(
        &self,
        side: usize,
        lift: &[BigInt; 2],
        q: u64,
        exponent: u32,
    ) -> Result<Option<(Column, u32, i32)>> {
        if side == 1 {
            if let Some(rule) = self.exceptions.rule(q)? {
                let (_, signed) = rule.contribution_big(&lift[0], &lift[1], exponent)?;
                return Ok((signed != 0).then_some((
                    Column::QuadraticExceptional { prime: q },
                    signed.unsigned_abs(),
                    signed.signum(),
                )));
            }
        }
        let prime = BigUint::from(q);
        let inverse = residue(&lift[1], &prime)
            .modinv(&prime)
            .ok_or("noninvertible ordinary descent coordinate")?;
        let root = ((&prime - residue(&lift[0], &prime)) * inverse % &prime)
            .to_u64()
            .ok_or("oversized ordinary descent root")?;
        let (column, sign) = orbit(side, q, root)?;
        Ok(Some((column, exponent, sign)))
    }
    fn leaf_side(
        &self,
        side: usize,
        lift: &[BigInt; 2],
        mut norm: BigUint,
        descend: bool,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        control.check()?;
        if norm.is_zero() {
            return Err("zero algebraic descent lift".into());
        }
        // The ramified quartic prime at two has zero anti-invariant log.
        if side == 0 {
            while !norm.bit(0) {
                norm >>= 1usize;
            }
        }
        let mut forest = self
            .forest
            .as_ref()
            .map(|f| {
                f.try_borrow_mut()
                    .map_err(|_| "recursive workspace is already in use")
            })
            .transpose()?;
        if let Some(forest) = &forest {
            forest.check()?;
        }
        // A registered prime can be divided before knowing its ideal log.
        // This also makes new cached primes available during the same search.
        let extra = forest
            .as_ref()
            .map(|f| f.registered_primes(side))
            .unwrap_or_default();
        let extra = extra
            .iter()
            .filter(|q| self.primes[side].binary_search(q).is_err());
        let mut terms = Vec::new();
        for (i, &q) in self.primes[side].iter().chain(extra).enumerate() {
            if i % 64 == 0 {
                control.check()?;
            }
            if norm.is_one() {
                break;
            }
            if (&norm % q) != BigUint::zero() {
                continue;
            }
            let mut exponent = 0u32;
            while (&norm % q) == BigUint::zero() {
                norm /= q;
                exponent += 1;
            }
            if let Some(term) = self.factor_term(side, lift, q, exponent)? {
                terms.push(term);
            }
        }
        if !norm.is_one() {
            if !descend {
                return Ok(None);
            }
            let Some(forest) = forest.as_ref() else {
                return Ok(None);
            };
            // Every registered prime on this side was removed above. Any remaining
            // ideal would need a new job, which a saturated forest cannot add.
            if !forest.has_capacity() {
                return Ok(None);
            }
            let Some(factors) = forest.factor(&norm, control)? else {
                return Ok(None);
            };
            for (q, exponent) in factors {
                if q < 2 || q > forest.bound() {
                    return Ok(None);
                }
                if let Some(term) = self.factor_term(side, lift, q, exponent)? {
                    terms.push(term);
                }
            }
        }
        let lookup = |column: &Column| {
            self.logs
                .get(column)
                .cloned()
                .or_else(|| forest.as_ref().and_then(|f| f.logs().get(column).cloned()))
        };
        let mut missing = terms
            .iter()
            .filter(|(c, _, _)| lookup(c).is_none())
            .map(|(c, _, _)| c.clone())
            .collect::<Vec<_>>();
        missing.sort_by(|a, b| b.prime().cmp(&a.prime()).then(a.cmp(b)));
        missing.dedup();
        if !missing.is_empty() {
            if !descend || missing.iter().any(|c| !matches!(c, Column::Ideal { .. })) {
                // Ordinary-ideal jobs cannot manufacture an exceptional log.
                return Ok(None);
            }
            let Some(forest) = forest.as_mut() else {
                return Ok(None);
            };
            if !forest.resolve(&missing, control)? {
                return Ok(None);
            }
        }
        let mut logarithm = BigUint::zero();
        for (column, exponent, sign) in terms {
            let value = self
                .logs
                .get(&column)
                .or_else(|| forest.as_ref().and_then(|f| f.logs().get(&column)))
                .ok_or("missing certified split ideal")?;
            let term = value * exponent % &self.group.n;
            logarithm = if sign < 0 {
                (logarithm + &self.group.n - term) % &self.group.n
            } else {
                (logarithm + term) % &self.group.n
            };
        }
        let full = self.evaluator.side_vector(side, lift)?;
        let mut lambda = self.units.project_side(side, &full)?;
        if side == 1 {
            // Exactly the denominator correction used by Normalizer::equation.
            lambda = (lambda + &self.group.n - &self.alpha_half) % &self.group.n;
        }
        // Virtual L((gamma))=psi(gamma)-kappa*lambda(gamma).
        Ok(Some(
            (logarithm + &self.kappa[side] * lambda) % &self.group.n,
        ))
    }
    fn search(
        &self,
        input: &Fp2,
        trials: u64,
        seed: u64,
        control: &linear::Control,
    ) -> Result<(BigUint, u64)> {
        self.search_with_purpose(input, trials, seed, control, cache::Purpose::Field)
    }
    fn search_with_purpose(
        &self,
        input: &Fp2,
        trials: u64,
        seed: u64,
        control: &linear::Control,
        purpose: cache::Purpose,
    ) -> Result<(BigUint, u64)> {
        control.check()?;
        if let Some(forest) = &self.forest {
            let forest = forest
                .try_borrow()
                .map_err(|_| "recursive workspace is already in use")?;
            if let Some(value) = forest.cached_field(input, purpose, control)? {
                // A generic entry for G can be promoted to its reserved slot.
                if purpose == cache::Purpose::CurveGenerator {
                    forest.remember_field(input, &value, purpose, control)?;
                }
                return Ok((value, 0));
            }
        }
        let h = (&self.group.p * &self.group.p - 1u32) / &self.group.n;
        if input.pow(&h, &self.group.p) == Fp2::one() {
            return Ok((BigUint::zero(), 0));
        }
        let mut rng = SplitMix64::new(seed);
        let bytes: Vec<_> = (0..2).flat_map(|_| rng.next_u64().to_le_bytes()).collect();
        let mut shift = BigUint::from_bytes_le(&bytes) % &self.group.n;
        let mut target = input.multiply(&self.generator.pow(&shift, &self.group.p), &self.group.p);
        let inverse_im = self
            .alpha
            .im
            .modinv(&self.group.p)
            .ok_or("degenerate common field root")?;
        for trial in 1..=trials {
            control.check()?;
            // Rational multipliers have zero ell-primary logarithm.
            let value = if target.im.is_zero() {
                Some(BigUint::zero())
            } else {
                let b = &target.im * &inverse_im % &self.group.p;
                let a = (&target.re + &self.group.p - (&b * &self.alpha.re % &self.group.p))
                    % &self.group.p;
                let ratio = a * b
                    .modinv(&self.group.p)
                    .ok_or("zero projective denominator")?
                    % &self.group.p;
                let [lift, _] = polynomial::gauss(&self.group.p, &ratio)?;
                // Recheck the congruence independently of lattice selection.
                if residue(&(&lift[0] - BigInt::from(ratio) * &lift[1]), &self.group.p)
                    != BigUint::zero()
                {
                    return Err("individual-log lift failed its projective congruence".into());
                }
                self.leaf(&lift, control)?
            };
            if let Some(value) = value {
                let result = (value + &self.group.n - &shift) % &self.group.n;
                if self.generator.pow(&(&h * &result), &self.group.p)
                    != input.pow(&h, &self.group.p)
                {
                    return Err("smooth-lift result failed exact field verification".into());
                }
                self.remember(input, &result, purpose, control)?;
                return Ok((result, trial));
            }
            shift = (shift + 1u32) % &self.group.n;
            target = target.multiply(&self.generator, &self.group.p);
        }
        Err("field-target trials exhausted without a verified result; a wider splitting or descent strategy is required".into())
    }
}
#[derive(clap::Args)]
pub struct Args {
    #[command(flatten)]
    cpu: CpuArgs,
    #[arg(long)]
    logs: std::path::PathBuf,
    /// Verified relation-graph extension tied to this exact base precomputation
    #[arg(long)]
    log_extension: Option<std::path::PathBuf>,
    /// Prepared, locked recursive workspace; unknown lift ideals are resolved automatically
    #[arg(long)]
    descent_directory: Option<std::path::PathBuf>,
    /// Canonical hex real and imaginary coordinates, separated by a comma
    #[arg(long, value_delimiter = ',', required = true)]
    element: Vec<String>,
    #[arg(long)]
    out: std::path::PathBuf,
    #[arg(long,default_value_t=100000,value_parser=clap::value_parser!(u64).range(1..=1000000))]
    trials: u64,
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Total cooperative budget, including rank replay
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    if args.out.try_exists()? {
        return Err("field-logarithm proof already exists; refusing overwrite".into());
    }
    let input: [String; 2] = args
        .element
        .try_into()
        .map_err(|_| "expected two field coordinates")?;
    // Syntax preflight must cover the widest supported SS characteristic;
    // the loaded polynomial supplies the exact field bound below.
    let bound = BigUint::one() << 256usize;
    for coordinate in &input {
        crate::sieve::number(coordinate, &bound)?;
    }
    if input == [String::from("0"), String::from("0")] {
        return Err("a field logarithm requires a nonzero element".into());
    }
    let mut control = args.cpu.control(args.seconds)?;
    let verified = load(&args.logs, &mut control)?;
    let record_digest = digest(&verified.record)?;
    let runtime = Runtime::configured(
        verified,
        args.log_extension.as_deref(),
        args.descent_directory.as_deref(),
        &control,
    )?;
    let target = element(&input, &runtime.group.p)?;
    let (value, trials) = runtime.search(&target, args.trials, args.seed, &control)?;
    let proof = Proof {
        schema: SCHEMA.into(),
        polynomial: runtime.units.proof.polynomial().clone(),
        element: input,
        logarithm: value.to_str_radix(16),
    };
    verify(&proof)?;
    control.check()?;
    crate::save_new(&args.out, &proof)?;
    eprintln!(
        "Individual-log search: {}",
        serde_json::json!({"method":"dual-side-smooth-lift/v1","trials":trials,"field_logs_sha256":record_digest})
    );
    println!(
        "{}",
        serde_json::json!({"curve":proof.polynomial.curve(),"logarithm":proof.logarithm,"verified":true,"complete_nfs":false})
    );
    Ok(())
}
pub(in crate::sieve) fn verify_file(path: &Path) -> Result<()> {
    let proof: Proof = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
    verify(&proof)?;
    println!(
        "{}",
        serde_json::json!({"curve":proof.polynomial.curve(),"logarithm":proof.logarithm,"verified":true,"complete_nfs":false})
    );
    Ok(())
}

#[derive(clap::Args)]
pub struct LiftArgs {
    #[command(flatten)]
    cpu: CpuArgs,
    #[arg(long)]
    logs: std::path::PathBuf,
    #[arg(long)]
    log_extension: Option<std::path::PathBuf>,
    #[arg(long)]
    descent_directory: Option<std::path::PathBuf>,
    /// Decimal a,b for the already chosen algebraic lift a+b*alpha
    #[arg(
        long,
        value_delimiter = ',',
        required = true,
        allow_hyphen_values = true
    )]
    coefficients: Vec<String>,
    #[arg(long)]
    out: std::path::PathBuf,
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
pub(in crate::sieve) fn run_lift(args: LiftArgs) -> Result<()> {
    if args.out.try_exists()? {
        return Err("field-lift proof already exists; refusing overwrite".into());
    }
    let values: [String; 2] = args
        .coefficients
        .try_into()
        .map_err(|_| "expected two lift coefficients")?;
    let lift = values
        .map(|v| polynomial::integer(&v))
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
    if lift
        .iter()
        .any(|v| v.magnitude() > &BigUint::from(1000000u32))
    {
        return Err("field-lift coefficients exceed one million".into());
    }
    let lift: [BigInt; 2] = lift.try_into().map_err(|_| "invalid lift dimension")?;
    if lift.iter().all(Zero::is_zero) {
        return Err("zero algebraic descent lift".into());
    }
    let mut control = args.cpu.control(args.seconds)?;
    let verified = load(&args.logs, &mut control)?;
    let runtime = Runtime::configured(
        verified,
        args.log_extension.as_deref(),
        args.descent_directory.as_deref(),
        &control,
    )?;
    let value = runtime.leaf(&lift, &control)?.ok_or(
        "lift contains an unknown or nonordinary ideal; a certified descent extension is required",
    )?;
    let a = residue(&lift[0], &runtime.group.p);
    let b = residue(&lift[1], &runtime.group.p);
    let image = Fp2 {
        re: (a + &b * &runtime.alpha.re) % &runtime.group.p,
        im: b * &runtime.alpha.im % &runtime.group.p,
    };
    let proof = Proof {
        schema: SCHEMA.into(),
        polynomial: runtime.units.proof.polynomial().clone(),
        element: [image.re.to_str_radix(16), image.im.to_str_radix(16)],
        logarithm: value.to_str_radix(16),
    };
    verify(&proof)?;
    runtime.remember(&image, &value, cache::Purpose::Field, &control)?;
    control.check()?;
    crate::save_new(&args.out, &proof)?;
    println!(
        "{}",
        serde_json::json!({"curve":proof.polynomial.curve(),"logarithm":proof.logarithm,"verified":true,"complete_nfs":false})
    );
    Ok(())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::workspace_cached_curve;
#[cfg(test)]
pub(super) use tests::workspace_lift;
