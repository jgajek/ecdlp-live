//! Unit classes modulo ell-th powers, with full principal-divisor certificates.
//! Vanishing valuations modulo ell and class-number coprimality imply W=u*v^ell.
mod sparse;
use super::*;
use crate::{
    pairing::{Fp2, Supersingular},
    sieve::{
        linear,
        relations::{self, Snapshot},
        Coefficient, Mode, System, MODULAR_SYSTEM,
    },
};
use num_traits::Zero;
use std::{collections::BTreeMap, fs, io::Write};

const SCHEMA: &str = "ecdlp-participant/sieve-unit-class/v1";
const METHOD: &str = "quadratic-full-divisor-mod-ell/v1";
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::sieve) struct Certificate {
    schema: String,
    method: String,
    source: Snapshot,
    coefficients: Vec<String>,
    quadratic_full_vector: [String; 2],
    quadratic_field_image: [String; 2],
    unit_rank_certified: bool,
    complete_nfs: bool,
}
impl Certificate {
    pub(super) fn polynomial(&self) -> &Polynomial {
        self.source.manifest.polynomial()
    }
    pub(super) fn full_vector(&self) -> &[String; 2] {
        &self.quadratic_full_vector
    }
    pub(super) fn verify_for_use(&self) -> Result<()> {
        let control = linear::Control::new(
            Instant::now() + Duration::from_secs(86400),
            Arc::new(AtomicBool::new(false)),
        );
        verify(self, &control)
    }
    pub(super) fn verify_for_use_controlled(&self, control: &linear::Control) -> Result<()> {
        verify(self, control)
    }
    pub(super) fn field_image(&self, control: Option<&linear::Control>) -> Result<Fp2> {
        if let Some(control) = control {
            self.verify_for_use_controlled(control)?;
        } else {
            self.verify_for_use()?;
        }
        let p = Supersingular::new(
            CurveId::from_str(self.polynomial().curve()).ok_or("unknown unit class field")?,
        )?
        .p;
        Ok(Fp2 {
            re: crate::sieve::number(&self.quadratic_field_image[0], &p)?,
            im: crate::sieve::number(&self.quadratic_field_image[1], &p)?,
        })
    }
}
fn system(source: &Snapshot, order: &BigUint) -> Result<System> {
    if source.manifest.has_quadratic_exceptions() {
        return Err("full-divisor unit-class construction requires ordinary-only sources".into());
    }
    let mut ideals = BTreeMap::new();
    for row in &source.rows {
        for p in &row.powers[1] {
            ideals.insert((p.prime, p.root), 0usize);
        }
    }
    for (i, value) in ideals.values_mut().enumerate() {
        *value = i + 1;
    }
    let mut rows = vec![Vec::new(); ideals.len() + 2];
    let last = rows.len() - 1;
    for (column, row) in source.rows.iter().enumerate() {
        // Snapshot verification proves the entire denominator divisor is J^-1.
        // Do not fold the two conjugate prime ideals or omit J here.
        rows[0].push((column, Coefficient::Signed(-1)));
        for p in &row.powers[1] {
            rows[ideals[&(p.prime, p.root)]].push((column, Coefficient::Signed(p.exponent.into())));
        }
        let value = crate::sieve::number(&row.full_maps[1][1], order)?;
        if !value.is_zero() {
            rows[last].push((column, Coefficient::Residue(value.to_str_radix(16))));
        }
    }
    let mut rhs = vec!["0".into(); rows.len()];
    rhs[last] = "1".into();
    Ok(System {
        schema: MODULAR_SYSTEM.into(),
        curve: source.manifest.polynomial().curve().into(),
        columns: source.rows.len(),
        rows,
        rhs: Some(rhs),
    })
}
fn residue(value: &BigInt, modulus: &BigUint) -> BigUint {
    let m = BigInt::from(modulus.clone());
    ((value % &m + &m) % &m).to_biguint().unwrap()
}
fn images(
    source: &Snapshot,
    coefficients: &[BigUint],
    control: &linear::Control,
) -> Result<([String; 2], [String; 2])> {
    let polynomial = source.manifest.polynomial();
    let pairing = Supersingular::new(
        CurveId::from_str(polynomial.curve()).ok_or("unknown unit-class field")?,
    )?;
    let _maps = Evaluator::new(polynomial)?; // Ranks, ell-unramifiedness and class-number bound.
    let alpha = polynomial.pairing_root()?;
    let mut full = [BigUint::zero(), BigUint::zero()];
    let mut values = Vec::with_capacity(coefficients.len());
    for (row, c) in source.rows.iter().zip(coefficients) {
        control.check()?;
        for (i, sum) in full.iter_mut().enumerate() {
            *sum =
                (&*sum + c * crate::sieve::number(&row.full_maps[1][i], &pairing.n)?) % &pairing.n;
        }
        let [a, b] = row.coefficients();
        let b = residue(&b, &pairing.p);
        let value = Fp2 {
            re: (residue(&a, &pairing.p) + &b * &alpha.re) % &pairing.p,
            im: b * &alpha.im % &pairing.p,
        };
        if value.re.is_zero() && value.im.is_zero() {
            return Err("zero finite-field unit-class factor".into());
        }
        values.push(value);
    }
    let fields = polynomial.polynomials()?;
    let u = residue(&fields[1][1], &pairing.n);
    let v = residue(&fields[1][2], &pairing.n);
    if full[1] != BigUint::one() || (&v * 2u32 * &full[0]) % &pairing.n != u {
        return Err("unit-class map normalization or quadratic trace identity failed".into());
    }
    // Shared four-bit multi-exponentiation avoids one long power per term.
    let mut result = Fp2::one();
    for window in (0..pairing.n.bits().div_ceil(4)).rev() {
        control.check()?;
        for _ in 0..4 {
            result = result.multiply(&result, &pairing.p);
        }
        let mut buckets: [Fp2; 16] = std::array::from_fn(|_| Fp2::one());
        for (i, (c, value)) in coefficients.iter().zip(&values).enumerate() {
            if i % 256 == 0 {
                control.check()?;
            }
            let digit = (0..4).fold(0usize, |d, j| d | (usize::from(c.bit(window * 4 + j)) << j));
            if digit != 0 {
                buckets[digit] = buckets[digit].multiply(value, &pairing.p);
            }
        }
        let mut running = Fp2::one();
        for value in buckets[1..].iter().rev() {
            running = running.multiply(value, &pairing.p);
            result = result.multiply(&running, &pairing.p);
        }
    }
    Ok((
        full.map(|v| v.to_str_radix(16)),
        [result.re.to_str_radix(16), result.im.to_str_radix(16)],
    ))
}
fn verify(proof: &Certificate, control: &linear::Control) -> Result<()> {
    if proof.schema != SCHEMA
        || proof.method != METHOD
        || !proof.unit_rank_certified
        || proof.complete_nfs
        || proof.source.manifest.has_quadratic_exceptions()
    {
        return Err("unsupported unit-class certificate or claim".into());
    }
    control.check()?;
    proof.source.verify_controlled(control)?;
    let order = Group::for_curve(
        CurveId::from_str(proof.source.manifest.polynomial().curve())
            .ok_or("unknown unit-class curve")?,
    )
    .order();
    if proof.coefficients.len() != proof.source.rows.len() {
        return Err("unit-class word dimension mismatch".into());
    }
    let coefficients: Vec<_> = proof
        .coefficients
        .iter()
        .map(|c| crate::sieve::number(c, &order))
        .collect::<Result<_>>()?;
    if coefficients.iter().any(BigUint::is_zero) {
        return Err("unit-class word contains unused relation rows".into());
    }
    let equations = system(&proof.source, &order)?;
    equations.validate()?;
    equations.verify(&order, Mode::Solve, &coefficients)?;
    let (full, image) = images(&proof.source, &coefficients, control)?;
    if full != proof.quadratic_full_vector || image != proof.quadratic_field_image {
        return Err("unit-class full map or finite-field image mismatch".into());
    }
    control.check()
}
#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    relations: PathBuf,
    #[arg(long)]
    out: PathBuf,
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
    #[arg(long,default_value_t=8,value_parser=clap::value_parser!(u32).range(1..=64))]
    attempts: u32,
    #[arg(long, default_value_t = 42)]
    seed: u64,
    #[arg(long)]
    filter: bool,
    /// Use at most this many initial saved relations; output retains only nonzero terms
    #[arg(long,default_value_t=100000,value_parser=clap::value_parser!(u32).range(1..=100000))]
    max_relations: u32,
}
fn control(seconds: u64) -> Result<linear::Control> {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    Ok(linear::Control::new(
        Instant::now() + Duration::from_secs(seconds),
        stop,
    ))
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    if args.out.try_exists()? {
        return Err("unit-class proof already exists; refusing overwrite".into());
    }
    let mut control = control(args.seconds)?;
    let mut source = relations::snapshot(&args.relations)?;
    source.rows.truncate(args.max_relations as usize);
    source.verify()?;
    let order = Group::for_curve(
        CurveId::from_str(source.manifest.polynomial().curve())
            .ok_or("unknown unit-class curve")?,
    )
    .order();
    let system = system(&source, &order)?;
    system.validate()?;
    eprintln!(
        "Unit-class system: {}",
        serde_json::json!({"equations":system.rows.len(),"variables":system.columns,"terms":system.rows.iter().map(Vec::len).sum::<usize>()})
    );
    // Check the number-field hypotheses before beginning a potentially long solve.
    Evaluator::new(source.manifest.polynomial())?;
    let answer = match sparse::search(&source, &order, &control)? {
        Some(answer) => answer,
        None => match order.bits().div_ceil(64) {
            1 => solve::<1>(&system, &order, &args, &mut control)?,
            2 => solve::<2>(&system, &order, &args, &mut control)?,
            3 => solve::<3>(&system, &order, &args, &mut control)?,
            4 => solve::<4>(&system, &order, &args, &mut control)?,
            5 => solve::<5>(&system, &order, &args, &mut control)?,
            6 => solve::<6>(&system, &order, &args, &mut control)?,
            7 => solve::<7>(&system, &order, &args, &mut control)?,
            8 => solve::<8>(&system, &order, &args, &mut control)?,
            9 => solve::<9>(&system, &order, &args, &mut control)?,
            _ => return Err("unsupported quadratic unit-class width".into()),
        },
    };
    system.verify(&order, Mode::Solve, &answer.vector)?;
    let mut coefficients = Vec::new();
    let mut rows = Vec::new();
    for (row, c) in source.rows.into_iter().zip(answer.vector) {
        if !c.is_zero() {
            rows.push(row);
            coefficients.push(c);
        }
    }
    source.rows = rows;
    let (full, image) = images(&source, &coefficients, &control)?;
    let proof = Certificate {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        source,
        coefficients: coefficients.iter().map(|c| c.to_str_radix(16)).collect(),
        quadratic_full_vector: full,
        quadratic_field_image: image,
        unit_rank_certified: true,
        complete_nfs: false,
    };
    verify(&proof, &control)?;
    let bytes = serde_json::to_vec(&proof)?;
    if bytes.len() as u64 + 1 > crate::sieve::MAX_BYTES {
        return Err("unit-class artifact exceeds 64 MiB".into());
    }
    if let Some(parent) = args.out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args.out)?;
    file.write_all(&bytes)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    crate::runtime::sync_parent(&args.out)?;
    println!(
        "{}",
        serde_json::json!({"curve":proof.source.manifest.polynomial().curve(),"terms":proof.coefficients.len(),"quadratic_unit_rank_certified":true,"complete_nfs":false})
    );
    Ok(())
}
fn solve<const L: usize>(
    system: &System,
    order: &BigUint,
    args: &Args,
    control: &mut linear::Control,
) -> Result<linear::Answer> {
    let search = if args.filter {
        linear::run_filtered::<L>
    } else {
        linear::run::<L>
    };
    search(
        system,
        order,
        Mode::Solve,
        args.attempts,
        args.seed,
        control,
    )
}
pub(in crate::sieve) fn verify_file(path: &Path) -> Result<()> {
    let proof: Certificate = crate::sieve::read(path)?;
    verify(&proof, &control(86400)?)?;
    println!(
        "{}",
        serde_json::json!({"curve":proof.source.manifest.polynomial().curve(),"terms":proof.coefficients.len(),"quadratic_unit_rank_certified":true,"complete_nfs":false})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn control() -> linear::Control {
        linear::Control::new(
            Instant::now() + Duration::from_secs(60),
            Arc::new(AtomicBool::new(false)),
        )
    }
    fn reference() -> Certificate {
        serde_json::from_str(include_str!("../../../fixtures/sieve-unit-class-ss36.json")).unwrap()
    }
    #[test]
    fn real_sparse_word_reconstructs_and_matches_the_independent_pell_unit_class() {
        let proof = reference();
        verify(&proof, &control()).unwrap();
        let polynomial = proof.source.manifest.polynomial();
        let group = Supersingular::new(CurveId::Ss36).unwrap();
        let answer = sparse::search(&proof.source, &group.n, &control())
            .unwrap()
            .unwrap();
        let expected: Vec<_> = proof
            .coefficients
            .iter()
            .map(|c| crate::sieve::number(c, &group.n).unwrap())
            .collect();
        assert_eq!(answer.vector, expected);
        system(&proof.source, &group.n)
            .unwrap()
            .verify(&group.n, Mode::Solve, &answer.vector)
            .unwrap();
        let pell: crate::sieve::units::Certificate =
            serde_json::from_str(include_str!("../../../fixtures/sieve-unit-maps-ss-36.json"))
                .unwrap();
        assert_eq!(
            polynomial.digest().unwrap(),
            pell.polynomial().digest().unwrap()
        );
        let raw = crate::sieve::number(&pell.quadratic.as_ref().unwrap().full_vector[1], &group.n)
            .unwrap();
        let image = Fp2 {
            re: crate::sieve::number(&proof.quadratic_field_image[0], &group.p).unwrap(),
            im: crate::sieve::number(&proof.quadratic_field_image[1], &group.p).unwrap(),
        };
        let h = (&group.p * &group.p - 1u32) / &group.n;
        assert_eq!(
            image.pow(&h, &group.p),
            pell.quadratic_field_image(None)
                .unwrap()
                .pow(&(&h * raw.modinv(&group.n).unwrap()), &group.p)
        );
    }
    #[test]
    fn incomplete_or_changed_divisors_maps_images_and_stopped_searches_never_certify() {
        let proof = reference();
        let mut short = proof.source.clone();
        short.rows.truncate(1);
        let order = Group::for_curve(CurveId::Ss36).order();
        assert!(sparse::search(&short, &order, &control())
            .unwrap()
            .is_none());
        let stopped = linear::Control::new(
            Instant::now() + Duration::from_secs(60),
            Arc::new(AtomicBool::new(true)),
        );
        assert!(sparse::search(&proof.source, &order, &stopped).is_err());
        assert!(verify(&proof, &stopped).is_err());
        for variant in 0..5 {
            let mut changed = proof.clone();
            match variant {
                0 => changed.coefficients[0] = "0".into(),
                1 => changed.quadratic_full_vector[1] = "0".into(),
                2 => changed.quadratic_field_image = ["0".into(), "0".into()],
                3 => changed.source.rows[0].powers[1][0].exponent += 1,
                _ => changed.complete_nfs = true,
            }
            assert!(verify(&changed, &control()).is_err());
        }
    }
    #[test]
    fn quadratic_only_sources_preserve_the_proved_unit_class() {
        let original = reference();
        let mut value = serde_json::to_value(&original).unwrap();
        value["source"]["manifest"]["method"] =
            "primitive-ordinary-smooth-quadratic-unit/v1".into();
        for row in value["source"]["rows"].as_array_mut().unwrap() {
            row["powers"][0] = serde_json::json!([]);
            row["full_maps"][0] = serde_json::json!([]);
        }
        let proof: Certificate = serde_json::from_value(value).unwrap();
        verify(&proof, &control()).unwrap();
        assert_eq!(proof.quadratic_full_vector, original.quadratic_full_vector);
        assert_eq!(proof.quadratic_field_image, original.quadratic_field_image);
        assert!(proof.source.manifest.require_two_sided().is_err());
        assert!(super::super::Witness::Relation(Box::new(proof))
            .into_anti(None)
            .is_ok());
    }
    #[test]
    fn real_ss128_quadratic_word_certifies_full_unit_rank_without_a_pell_period() {
        let proof: Certificate = serde_json::from_str(include_str!(
            "../../../fixtures/sieve-unit-class-ss128.json"
        ))
        .unwrap();
        verify(&proof, &control()).unwrap();
        assert_eq!(proof.coefficients.len(), 7002);
        assert_eq!(proof.quadratic_full_vector[1], "1");
        assert!(proof.source.manifest.require_two_sided().is_err());
        let units = super::super::Witness::Relation(Box::new(proof.clone()))
            .into_anti(None)
            .unwrap();
        assert_eq!(units.order, Group::for_curve(CurveId::Ss128).order());
        assert_eq!(
            units.project_side(1, &proof.quadratic_full_vector).unwrap(),
            BigUint::one()
        );
        let mut bad = proof;
        bad.source.rows[0].powers[1][0].exponent += 1;
        assert!(verify(&bad, &control()).is_err());
    }
}
