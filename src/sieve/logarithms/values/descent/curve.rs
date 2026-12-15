//! Original-curve recovery through two verified ell-primary pairing logarithms.
use super::*;
use crate::general::{Group, Point};
use ecdlp_core::big_weierstrass::BigPoint;

const SCHEMA: &str = "ecdlp-participant/sieve-curve-logarithm/v1";
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    schema: String,
    polynomial: polynomial::Certificate,
    target: [String; 2],
    generator_log: String,
    target_log: String,
    scalar: String,
}
fn target(coordinates: &[String; 2], pairing: &Supersingular, group: &Group) -> Result<Point> {
    let point = Point::Big(BigPoint::Affine(
        crate::sieve::number(&coordinates[0], &pairing.p)?,
        crate::sieve::number(&coordinates[1], &pairing.p)?,
    ));
    group.validate(&point)?;
    Ok(point)
}
fn recover(group: &Group, target: &Point, base: &BigUint, value: &BigUint) -> Result<BigUint> {
    let order = group.order();
    if base >= &order || value >= &order {
        return Err("pairing logarithm is outside the scalar field".into());
    }
    let inverse = base
        .modinv(&order)
        .ok_or("zero curve-generator logarithm")?;
    let scalar = value * inverse % order;
    if scalar.is_zero() || group.scale(&group.generator(), &scalar) != *target {
        return Err("pairing-log scalar fails original curve multiplication".into());
    }
    Ok(scalar)
}
fn field_proof(polynomial: &polynomial::Certificate, image: &Fp2, logarithm: &str) -> super::Proof {
    super::Proof {
        schema: super::SCHEMA.into(),
        polynomial: polynomial.clone(),
        element: [image.re.to_str_radix(16), image.im.to_str_radix(16)],
        logarithm: logarithm.into(),
    }
}
fn verify(proof: &Proof) -> Result<()> {
    if proof.schema != SCHEMA {
        return Err("unsupported curve-logarithm schema".into());
    }
    let id = CurveId::from_str(proof.polynomial.curve()).ok_or("unknown curve-log curve")?;
    let pairing = Supersingular::new(id)?;
    // Validate the full polynomial setup before accepting any field coordinates.
    proof.polynomial.polynomials()?;
    let group = Group::for_curve(id);
    let point = target(&proof.target, &pairing, &group)?;
    let base = pairing
        .apply(&group.generator())?
        .ok_or("identity generator pairing")?;
    let image = pairing.apply(&point)?.ok_or("identity target pairing")?;
    super::verify(&field_proof(&proof.polynomial, &base, &proof.generator_log))?;
    super::verify(&field_proof(&proof.polynomial, &image, &proof.target_log))?;
    let base_log = crate::sieve::number(&proof.generator_log, &pairing.n)?;
    let target_log = crate::sieve::number(&proof.target_log, &pairing.n)?;
    let scalar = crate::sieve::number(&proof.scalar, &pairing.n)?;
    if recover(&group, &point, &base_log, &target_log)? != scalar {
        return Err("curve-log result does not match the certified field-log ratio".into());
    }
    Ok(())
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
    #[arg(long)]
    descent_directory: Option<std::path::PathBuf>,
    /// Canonical hexadecimal affine x,y coordinates, separated by a comma
    #[arg(long, value_delimiter = ',', required = true)]
    target: Vec<String>,
    #[arg(long)]
    out: std::path::PathBuf,
    /// Maximum trials for each of the generator and target field-log searches
    #[arg(long,default_value_t=100000,value_parser=clap::value_parser!(u64).range(1..=crate::sieve::MAX_FIELD_TRIALS))]
    trials: u64,
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Total cooperative budget, including one full precomputation replay
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    if args.out.try_exists()? {
        return Err("curve-logarithm proof already exists; refusing overwrite".into());
    }
    let coordinates: [String; 2] = args
        .target
        .try_into()
        .map_err(|_| "expected two target coordinates")?;
    let bound = BigUint::one() << 256usize;
    for coordinate in &coordinates {
        crate::sieve::number(coordinate, &bound)?;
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
    let polynomial = runtime.units.proof.polynomial();
    let group = Group::for_curve(CurveId::from_str(polynomial.curve()).ok_or("unknown curve")?);
    let point = target(&coordinates, &runtime.group, &group)?;
    let (proof, trials) = recover_target(&runtime, &point, args.trials, args.seed, &control)?;
    crate::save_new(&args.out, &proof)?;
    telemetry(&record_digest, trials);
    println!(
        "{}",
        serde_json::json!({"curve":proof.polynomial.curve(),"scalar":proof.scalar,"verified":true,"complete_nfs":false})
    );
    Ok(())
}
fn telemetry(record_digest: &str, trials: [u64; 2]) {
    eprintln!(
        "Curve-log search: {}",
        serde_json::json!({"method":"tate-dual-side-smooth-lift/v1","trials":trials,"field_logs_sha256":record_digest})
    );
}
fn recover_target(
    runtime: &Runtime,
    point: &Point,
    trials: u64,
    seed: u64,
    control: &linear::Control,
) -> Result<(Proof, [u64; 2])> {
    let polynomial = runtime.units.proof.polynomial();
    let group = Group::for_curve(CurveId::from_str(polynomial.curve()).ok_or("unknown curve")?);
    group.validate(point)?;
    let Point::Big(BigPoint::Affine(x, y)) = point else {
        return Err("an affine supersingular target is required".into());
    };
    control.check()?;
    let base = runtime
        .group
        .apply(&group.generator())?
        .ok_or("identity generator pairing")?;
    let image = runtime
        .group
        .apply(point)?
        .ok_or("identity target pairing")?;
    let (base_log, base_trials) = runtime.search_with_purpose(
        &base,
        trials,
        seed,
        control,
        cache::Purpose::CurveGenerator,
    )?;
    let (target_log, target_trials) =
        runtime.search(&image, trials, seed.wrapping_add(1), control)?;
    let scalar = recover(&group, point, &base_log, &target_log)?;
    let proof = Proof {
        schema: SCHEMA.into(),
        polynomial: polynomial.clone(),
        target: [x.to_str_radix(16), y.to_str_radix(16)],
        generator_log: base_log.to_str_radix(16),
        target_log: target_log.to_str_radix(16),
        scalar: scalar.to_str_radix(16),
    };
    verify(&proof)?;
    control.check()?;
    Ok((proof, [base_trials, target_trials]))
}
pub(crate) struct PreparedCurve {
    verified: Verified,
    record_digest: String,
    extension: Option<std::path::PathBuf>,
    descent_directory: Option<std::path::PathBuf>,
    trials: u64,
    seed: u64,
    control: linear::Control,
}
impl PreparedCurve {
    pub(crate) fn stopped(&self) -> bool {
        self.control
            .stop_flag()
            .load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(crate) fn solve(mut self, point: &Point, fresh_seconds: Option<u64>) -> Result<BigUint> {
        if let Some(seconds) = fresh_seconds {
            if !(1..=86400).contains(&seconds) {
                return Err("invalid post-beacon sieve search budget".into());
            }
            self.control.reset_deadline(seconds)?;
        }
        let runtime = Runtime::configured(
            self.verified,
            self.extension.as_deref(),
            self.descent_directory.as_deref(),
            &self.control,
        )?;
        let (proof, counts) =
            recover_target(&runtime, point, self.trials, self.seed, &self.control)?;
        telemetry(&self.record_digest, counts);
        crate::sieve::number(&proof.scalar, &runtime.group.n)
    }
}
pub(in crate::sieve) fn prepare(
    id: CurveId,
    search: crate::sieve::FieldSearch<'_>,
) -> Result<PreparedCurve> {
    let crate::sieve::FieldSearch {
        logs: directory,
        extension,
        descent_directory,
        trials,
        seed,
        seconds,
        threads,
    } = search;
    Supersingular::new(id)?;
    if !(1..=crate::sieve::MAX_FIELD_TRIALS).contains(&trials) || !(1..=86400).contains(&seconds) {
        return Err("invalid sieve search budget".into());
    }
    let mut control = control_with_threads(seconds, threads)?;
    let verified = load(directory, &mut control)?;
    let record_digest = digest(&verified.record)?;
    if verified.record.curve != id.as_str() {
        return Err("field-log precomputation belongs to a different curve".into());
    }
    Ok(PreparedCurve {
        verified,
        record_digest,
        extension: extension.map(Path::to_path_buf),
        descent_directory: descent_directory.map(Path::to_path_buf),
        trials,
        seed,
        control,
    })
}
pub(in crate::sieve) fn solve(
    id: CurveId,
    point: &Point,
    search: crate::sieve::FieldSearch<'_>,
) -> Result<BigUint> {
    prepare(id, search)?.solve(point, None)
}
pub(in crate::sieve) fn verify_file(path: &Path) -> Result<()> {
    let proof: Proof = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
    verify(&proof)?;
    println!(
        "{}",
        serde_json::json!({"curve":proof.polynomial.curve(),"scalar":proof.scalar,"verified":true,"complete_nfs":false})
    );
    Ok(())
}

#[cfg(test)]
pub(super) fn test_cached_curve(runtime: &Runtime, control: &linear::Control) -> Result<()> {
    let reference: Proof = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-curve-target-ss36.json"
    ))?;
    let group = Group::for_curve(CurveId::Ss36);
    let point = target(&reference.target, &runtime.group, &group)?;
    let g = runtime
        .group
        .apply(&group.generator())?
        .ok_or("missing generator pairing")?;
    let q = runtime
        .group
        .apply(&point)?
        .ok_or("missing target pairing")?;
    runtime.remember(
        &g,
        &crate::sieve::number(&reference.generator_log, &runtime.group.n)?,
        cache::Purpose::Field,
        control,
    )?;
    runtime.remember(
        &q,
        &crate::sieve::number(&reference.target_log, &runtime.group.n)?,
        cache::Purpose::Field,
        control,
    )?;
    // No trials are available. Both exact pairing images must use checked answers.
    let (proof, trials) = recover_target(runtime, &point, 0, 1234567, control)?;
    assert_eq!(trials, [0, 0]);
    assert_eq!(proof.scalar, reference.scalar);
    verify(&proof)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_pairings_match_independent_full_denominator_python_vectors() {
        let vectors: serde_json::Value =
            serde_json::from_str(include_str!("../../../../../fixtures/sieve-pairings.json"))
                .unwrap();
        let scalar =
            BigUint::parse_bytes(vectors["scalar"].as_str().unwrap().as_bytes(), 16).unwrap();
        for case in vectors["cases"].as_array().unwrap() {
            let id = CurveId::from_str(case["curve"].as_str().unwrap()).unwrap();
            let group = Group::for_curve(id);
            let pairing = Supersingular::new(id).unwrap();
            let coords: [String; 2] = serde_json::from_value(case["target"].clone()).unwrap();
            let point = target(&coords, &pairing, &group).unwrap();
            assert_eq!(point, group.scale(&group.generator(), &scalar));
            for (key, q) in [
                ("base_pairing", group.generator()),
                ("target_pairing", point),
            ] {
                let coords: [String; 2] = serde_json::from_value(case[key].clone()).unwrap();
                assert_eq!(
                    pairing.apply(&q).unwrap().unwrap(),
                    element(&coords, &pairing.p).unwrap()
                );
            }
        }
    }
    #[test]
    fn field_log_ratios_require_valid_ranges_and_the_original_curve_equation() {
        for id in [
            CurveId::Ss36,
            CurveId::Ss52,
            CurveId::Ss128,
            CurveId::Ss192,
            CurveId::Ss256,
        ] {
            let group = Group::for_curve(id);
            let n = group.order();
            let scalar = BigUint::from(123456789u32);
            let point = group.scale(&group.generator(), &scalar);
            let base = BigUint::from(17u32);
            let value = &base * &scalar % &n;
            assert_eq!(recover(&group, &point, &base, &value).unwrap(), scalar);
            assert!(recover(&group, &point, &BigUint::zero(), &value).is_err());
            assert!(recover(&group, &point, &n, &value).is_err());
            assert!(recover(&group, &point, &base, &(&value + 1u32)).is_err());
            assert!(recover(&group, &point, &base, &n).is_err());
            let pairing = Supersingular::new(id).unwrap();
            assert!(target(&["0".into(), "0".into()], &pairing, &group).is_err());
            assert!(target(&[pairing.p.to_str_radix(16), "0".into()], &pairing, &group).is_err());
        }
    }
}
