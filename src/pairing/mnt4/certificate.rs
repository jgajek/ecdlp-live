use super::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
const SCHEMA: &str = "ecdlp-participant/mnt4-pairing/v1";
const ATE_SCHEMA: &str = "ecdlp-participant/mnt4-pairing/v2";
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Algorithm {
    Tate,
    Ate,
}
impl Algorithm {
    pub fn apply(self, t: &Tate, point: &Point) -> Result<Option<Element>> {
        match self {
            Self::Tate => t.apply(point, false),
            Self::Ate => t.ate(point),
        }
    }
}
#[derive(clap::Args)]
pub(crate) struct Args {
    /// Compressed MNT4-126 point; no discrete logarithm is required
    #[arg(long, required_unless_present = "scalar", conflicts_with = "scalar")]
    target: Option<String>,
    /// Known scalar in canonical hexadecimal, for component checks
    #[arg(long, required_unless_present = "target", conflicts_with = "target")]
    scalar: Option<String>,
    /// Pairing normalization; old Tate certificates retain exact v1 replay
    #[arg(long, value_enum, default_value = "ate")]
    pairing: Algorithm,
    #[arg(long)]
    out: PathBuf,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    schema: String,
    curve: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pairing: Option<Algorithm>,
    characteristic: String,
    subgroup_order: String,
    embedding_degree: u32,
    nonresidue: String,
    extension_curve_order: String,
    g2: [[String; 4]; 2],
    target: [String; 2],
    generator_image: [String; 4],
    target_image: [String; 4],
}
fn number(s: &str, modulus: &BigUint) -> Result<BigUint> {
    if s.is_empty() || s.len() > modulus.bits().div_ceil(4) as usize {
        return Err("oversized MNT4 field/scalar value".into());
    }
    let n = BigUint::parse_bytes(s.as_bytes(), 16).ok_or("invalid MNT4 hexadecimal value")?;
    if n >= *modulus || n.to_str_radix(16) != s {
        return Err("noncanonical or unreduced MNT4 value".into());
    }
    Ok(n)
}
fn strings(t: &Tate, value: Element) -> [String; 4] {
    t.field.decode(value).map(|v| v.to_str_radix(16))
}
fn element(t: &Tate, values: &[String; 4]) -> Result<Element> {
    let values = values
        .iter()
        .map(|v| number(v, &t.field.p))
        .collect::<Result<Vec<_>>>()?;
    Ok(t.field.encode(&values.try_into().unwrap()))
}
fn build(t: &Tate, target: &Point, algorithm: Algorithm) -> Result<Proof> {
    let Point::Big(BigPoint::Affine(x, y)) = target else {
        return Err("nonidentity MNT4 target required".into());
    };
    let (ex, ey) = t.evaluation.ok_or("missing MNT4 G2 point")?;
    Ok(Proof {
        schema: if algorithm == Algorithm::Tate {
            SCHEMA
        } else {
            ATE_SCHEMA
        }
        .into(),
        curve: "mnt4-126".into(),
        pairing: (algorithm == Algorithm::Ate).then_some(algorithm),
        characteristic: t.field.p.to_str_radix(16),
        subgroup_order: t.n.to_str_radix(16),
        embedding_degree: 4,
        nonresidue: t.field.nonresidue.to_str_radix(16),
        extension_curve_order: t.order_fp4.to_str_radix(16),
        g2: [strings(t, ex), strings(t, ey)],
        target: [x.to_str_radix(16), y.to_str_radix(16)],
        generator_image: strings(
            t,
            algorithm
                .apply(t, &t.group.generator())?
                .ok_or("identity generator")?,
        ),
        target_image: strings(t, algorithm.apply(t, target)?.ok_or("identity target")?),
    })
}
fn verify(proof: &Proof) -> Result<()> {
    let algorithm = match (proof.schema.as_str(), proof.pairing) {
        (SCHEMA, None) => Algorithm::Tate,
        (ATE_SCHEMA, Some(Algorithm::Ate)) => Algorithm::Ate,
        _ => return Err("invalid MNT4 pairing schema or normalization".into()),
    };
    if proof.curve != "mnt4-126" || proof.embedding_degree != 4 {
        return Err("invalid MNT4 pairing certificate schema or curve".into());
    }
    let default = Tate::parameters(None)?;
    if proof.characteristic != default.field.p.to_str_radix(16)
        || proof.subgroup_order != default.n.to_str_radix(16)
        || proof.extension_curve_order != default.order_fp4.to_str_radix(16)
    {
        return Err("MNT4 published parameter or extension-order mismatch".into());
    }
    let mut t = Tate::parameters(Some(number(&proof.nonresidue, &default.field.p)?))?;
    t.evaluation = Some((element(&t, &proof.g2[0])?, element(&t, &proof.g2[1])?));
    t.validate_evaluation(t.evaluation)?;
    let target = Point::Big(BigPoint::Affine(
        number(&proof.target[0], &t.field.p)?,
        number(&proof.target[1], &t.field.p)?,
    ));
    t.group.validate(&target)?;
    for (point, expected) in [
        (t.group.generator(), &proof.generator_image),
        (target, &proof.target_image),
    ] {
        if algorithm.apply(&t, &point)? != Some(element(&t, expected)?) {
            return Err("MNT4 pairing image replay mismatch".into());
        }
    }
    Ok(())
}
pub(crate) fn create(args: Args) -> Result<()> {
    if args.out.try_exists()? {
        return Err("MNT4 certificate already exists; refusing overwrite".into());
    }
    let t = Tate::new()?;
    let target = if let Some(scalar) = args.scalar {
        let n = number(&scalar, &t.n)?;
        if n.is_zero() {
            return Err("nonzero MNT4 scalar required".into());
        }
        t.group.scale(&t.group.generator(), &n)
    } else {
        let key = args.target.ok_or("MNT4 target required")?;
        if key.len() != 34 {
            return Err("MNT4 compressed point must contain 17 bytes".into());
        }
        t.group.decode(&hex::decode(key)?)?
    };
    let proof = build(&t, &target, args.pairing)?;
    verify(&proof)?;
    crate::save_new(&args.out, &proof)?;
    println!(
        "{}",
        serde_json::json!({"verified":true,"curve":"mnt4-126","pairing":args.pairing,"embedding_degree":4,"complete_nfs":false})
    );
    Ok(())
}
pub(crate) fn verify_file(path: &Path) -> Result<()> {
    let proof: Proof = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
    verify(&proof)?;
    println!(
        "{}",
        serde_json::json!({"verified":true,"curve":"mnt4-126","pairing":proof.pairing.unwrap_or(Algorithm::Tate),"embedding_degree":4,"complete_nfs":false})
    );
    Ok(())
}
