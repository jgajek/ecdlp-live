//! Replayable full-column-rank witnesses. No probabilistic acceptance test.
//! Nondegenerate CG directions give a nonsingular diagonal Gram matrix for
//! B=A^T D A; hence rank(A)=columns. Early termination proves no such claim.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};

const SCHEMA: &str = "ecdlp-participant/sieve-rank-certificate/v1";
const METHOD_V1: &str = "filtered-normal-cg-replay/v1";
const METHOD_V2: &str = "filtered-normal-cg-replay/v2";
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum Witness {
    Elimination {},
    Conjugate {
        diagonal: Vec<String>,
        start: Vec<String>,
        gram: Vec<String>,
    },
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::sieve) struct Certificate {
    schema: String,
    method: String,
    system_sha256: String,
    curve: String,
    columns: usize,
    filter: bool,
    pivots: usize,
    core_rows: usize,
    core_columns: usize,
    core_sha256: String,
    witness: Witness,
}

fn digest<const L: usize>(matrix: &Matrix<L>, control: &Control) -> Result<String> {
    // Canonical across native limb widths; stream rather than build dense data.
    let mut hash = Sha256::new();
    hash.update(b"ecdlp/sparse-rank-core/v1\n");
    hash.update(format!("{} {}\n", matrix.rows(), matrix.columns));
    for row in 0..matrix.rows() {
        control.check()?;
        for i in matrix.offsets[row]..matrix.offsets[row + 1] {
            hash.update(format!(
                "{} {} {}\n",
                row,
                matrix.indices[i],
                matrix.f.decode(matrix.values[i]).to_str_radix(16)
            ));
        }
    }
    Ok(hex::encode(hash.finalize()))
}
fn replay<const L: usize>(
    matrix: &Matrix<L>,
    diagonal: Vec<Uint<L>>,
    start: Vec<Uint<L>>,
    expected: Option<&[String]>,
    control: &mut Control,
) -> Result<Option<Vec<String>>> {
    let n = matrix.columns;
    if n == 0
        || diagonal.len() != matrix.rows()
        || start.len() != n
        || diagonal.contains(&Uint::ZERO)
        || expected.is_some_and(|g| g.len() != n)
    {
        return Err("rank witness dimensions or diagonal are invalid".into());
    }
    let f = matrix.f;
    let mut operator = Operator {
        matrix,
        diagonal: Some(diagonal),
        scratch: vec![Uint::ZERO; matrix.rows()],
    };
    let mut residual = start;
    let mut direction = residual.clone();
    let mut product = vec![Uint::ZERO; n];
    let mut norm = dot(&f, &residual, &residual, control)?;
    let mut gram = Vec::with_capacity(n);
    for step in 0..n {
        control.check()?;
        if norm == Uint::ZERO {
            return Ok(None);
        }
        operator.apply(&direction, &mut product, control)?;
        let denominator = dot(&f, &direction, &product, control)?;
        let Some(inverse) = f.inverse(denominator) else {
            return Ok(None);
        };
        let entry = f.decode(denominator).to_str_radix(16);
        if expected.is_some_and(|values| values[step] != entry) {
            return Err("rank witness Gram entry does not match exact replay".into());
        }
        gram.push(entry);
        let alpha = f.mul(norm, inverse);
        vectors::update(&mut residual, 1, 1, control, |base, part| {
            for (i, value) in part.iter_mut().enumerate() {
                *value = f.sub(*value, f.mul(alpha, product[base + i]));
            }
        })?;
        if step + 1 == n {
            return Ok(residual.iter().all(|&x| x == Uint::ZERO).then_some(gram));
        }
        // Early zero residual or an isotropic residual cannot certify n
        // independent directions. In particular, solving B*x=c is insufficient.
        let next_norm = dot(&f, &residual, &residual, control)?;
        let beta = f.mul(
            next_norm,
            f.inverse(norm).ok_or("lost nonzero rank recurrence norm")?,
        );
        vectors::update(&mut direction, 1, 1, control, |base, part| {
            for (i, value) in part.iter_mut().enumerate() {
                *value = f.add(residual[base + i], f.mul(beta, *value));
            }
        })?;
        norm = next_norm;
    }
    unreachable!()
}
fn context<const L: usize>(
    system: &System,
    modulus: &BigUint,
    filtered: bool,
    legacy_filter: bool,
    control: &Control,
) -> Result<(Matrix<L>, usize)> {
    let matrix = Matrix::<L>::new(system, modulus, control)?;
    if !filtered {
        return Ok((matrix, 0));
    }
    // Coefficient rank is independent of the affine RHS, including consistency.
    let reduced = if legacy_filter {
        filter::reduce_legacy(&matrix, None, control)?
    } else {
        filter::reduce(&matrix, None, control)?
    };
    let pivots = reduced.rank_pivots();
    if reduced.free_column().is_some() || reduced.matrix.columns + pivots != system.columns {
        return Err("free columns prevent a full-column-rank certificate".into());
    }
    Ok((reduced.matrix, pivots))
}
pub(in crate::sieve) fn build<const L: usize>(
    system: &System,
    modulus: &BigUint,
    filtered: bool,
    attempts: u32,
    seed: u64,
    control: &mut Control,
) -> Result<Certificate> {
    let (matrix, pivots) = context::<L>(system, modulus, filtered, false, control)?;
    if matrix.rows() < matrix.columns {
        return Err("fewer core rows than columns; full column rank is impossible".into());
    }
    let mut witness = (matrix.columns == 0).then_some(Witness::Elimination {});
    let mut rng = SplitMix64::new(seed ^ 0x7261_6e6b_6372_7431);
    for _ in 0..attempts {
        if witness.is_some() {
            break;
        }
        control.check()?;
        let diagonal: Vec<_> = (0..matrix.rows())
            .map(|_| random(&matrix.f, modulus, &mut rng, true))
            .collect();
        let start: Vec<_> = (0..matrix.columns)
            .map(|_| random(&matrix.f, modulus, &mut rng, false))
            .collect();
        if let Some(gram) = replay(&matrix, diagonal.clone(), start.clone(), None, control)? {
            witness = Some(Witness::Conjugate {
                diagonal: diagonal
                    .into_iter()
                    .map(|v| matrix.f.decode(v).to_str_radix(16))
                    .collect(),
                start: start
                    .into_iter()
                    .map(|v| matrix.f.decode(v).to_str_radix(16))
                    .collect(),
                gram,
            });
        }
    }
    let witness = witness.ok_or(
        "rank witness attempts exhausted; this does not prove rank deficiency or inconsistency",
    )?;
    Ok(Certificate {
        schema: SCHEMA.into(),
        method: if filtered { METHOD_V2 } else { METHOD_V1 }.into(),
        system_sha256: system.digest()?,
        curve: system.curve.clone(),
        columns: system.columns,
        filter: filtered,
        pivots,
        core_rows: matrix.rows(),
        core_columns: matrix.columns,
        core_sha256: digest(&matrix, control)?,
        witness,
    })
}
pub(in crate::sieve) fn verify<const L: usize>(
    system: &System,
    modulus: &BigUint,
    certificate: &Certificate,
    control: &mut Control,
) -> Result<()> {
    if certificate.schema != SCHEMA
        || (certificate.method != METHOD_V1 && certificate.method != METHOD_V2)
        || (certificate.method == METHOD_V2 && !certificate.filter)
        || certificate.system_sha256 != system.digest()?
        || certificate.curve != system.curve
        || certificate.columns != system.columns
    {
        return Err("rank certificate identity, schema or method mismatch".into());
    }
    let (matrix, pivots) = context::<L>(
        system,
        modulus,
        certificate.filter,
        certificate.method == METHOD_V1,
        control,
    )?;
    if certificate.pivots != pivots
        || certificate.core_rows != matrix.rows()
        || certificate.core_columns != matrix.columns
        || certificate.core_sha256 != digest(&matrix, control)?
        || pivots + matrix.columns != system.columns
    {
        return Err("rank certificate core or pivot metadata mismatch".into());
    }
    match &certificate.witness {
        Witness::Elimination {} if matrix.columns == 0 => Ok(()),
        Witness::Conjugate {
            diagonal,
            start,
            gram,
        } => {
            if diagonal.len() != matrix.rows()
                || start.len() != matrix.columns
                || gram.len() != matrix.columns
                || matrix.rows() < matrix.columns
            {
                return Err("rank witness dimensions do not match the core".into());
            }
            let parse = |values: &[String]| -> Result<Vec<Uint<L>>> {
                values
                    .iter()
                    .map(|s| super::super::number(s, modulus).map(|v| matrix.f.encode(&v)))
                    .collect()
            };
            if replay(
                &matrix,
                parse(diagonal)?,
                parse(start)?,
                Some(gram),
                control,
            )?
            .is_none()
            {
                return Err("rank witness broke down or ended before a complete basis".into());
            }
            Ok(())
        }
        _ => Err("elimination witness requires a zero-column core".into()),
    }
}

fn control(seconds: u64, threads: usize) -> Result<Control> {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let mut control = Control::new(Instant::now() + Duration::from_secs(seconds), stop);
    control.set_threads(threads)?;
    Ok(control)
}
pub(in crate::sieve) fn create_file(
    system: &Path,
    out: &Path,
    filtered: bool,
    attempts: u32,
    seed: u64,
    seconds: u64,
    threads: usize,
) -> Result<()> {
    if out.try_exists()? {
        return Err("rank certificate already exists; refusing overwrite".into());
    }
    let system: System = crate::sieve::read_log(system)?;
    let modulus = system.validate()?;
    let mut control = control(seconds, threads)?;
    macro_rules! prove {
        ($limbs:literal) => {
            build::<$limbs>(&system, &modulus, filtered, attempts, seed, &mut control)?
        };
    }
    let proof = match modulus
        .bits()
        .div_ceil(u64::from(crypto_bigint::Word::BITS))
    {
        1 => prove!(1),
        2 => prove!(2),
        3 => prove!(3),
        4 => prove!(4),
        5 => prove!(5),
        6 => prove!(6),
        7 => prove!(7),
        8 => prove!(8),
        9 => prove!(9),
        _ => return Err("unsupported native rank modulus width".into()),
    };
    crate::save_new(out, &proof)?;
    println!(
        "{}",
        serde_json::json!({"full_column_rank":true,"rank":system.columns,"core_columns":proof.core_columns,"pivots":proof.pivots,"field_logs_certified":false})
    );
    Ok(())
}
pub(in crate::sieve) fn verify_file(
    system: &Path,
    certificate: &Path,
    seconds: u64,
    threads: usize,
) -> Result<()> {
    let system: System = crate::sieve::read_log(system)?;
    let proof: Certificate = crate::sieve::read_log(certificate)?;
    let mut control = control(seconds, threads)?;
    verify_certificate(&system, &proof, &mut control)?;
    println!(
        "{}",
        serde_json::json!({"full_column_rank":true,"rank":system.columns,"core_columns":proof.core_columns,"pivots":proof.pivots,"field_logs_certified":false})
    );
    Ok(())
}
pub(in crate::sieve) fn verify_certificate(
    system: &System,
    proof: &Certificate,
    control: &mut Control,
) -> Result<()> {
    let modulus = system.validate()?;
    macro_rules! replay {
        ($limbs:literal) => {
            verify::<$limbs>(system, &modulus, proof, control)?
        };
    }
    match modulus
        .bits()
        .div_ceil(u64::from(crypto_bigint::Word::BITS))
    {
        1 => replay!(1),
        2 => replay!(2),
        3 => replay!(3),
        4 => replay!(4),
        5 => replay!(5),
        6 => replay!(6),
        7 => replay!(7),
        8 => replay!(8),
        9 => replay!(9),
        _ => return Err("unsupported native rank modulus width".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
