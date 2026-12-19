//! Bounded native search. Floating-point scores never certify mathematics.
use super::*;
use crate::sieve::{factor_base, linear::Control};
use ecdlp_core::rho::SplitMix64;
use num_traits::ToPrimitive;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const POWER_BOUND: u64 = 65536;
#[derive(clap::Args)]
pub struct Args {
    #[arg(long,default_value="ss-128",value_parser=crate::parse_curve)]
    curve: String,
    /// Primitive combinations of the reduced basis within this square
    #[arg(long,default_value_t=4,value_parser=clap::value_parser!(u32).range(1..=16))]
    search_radius: u32,
    #[arg(long,default_value_t=2000,value_parser=clap::value_parser!(u32).range(2..=10000))]
    prime_bound: u32,
    /// Physical coefficients sampled uniformly, conditioned on coprimality
    #[arg(long,default_value_t=32768,value_parser=clap::value_parser!(u32).range(1..=1000000))]
    sample_radius: u32,
    #[arg(long,default_value_t=1024,value_parser=clap::value_parser!(u32).range(64..=16384))]
    samples: u32,
    #[arg(long, default_value_t = 17)]
    seed: u64,
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    seconds: u64,
    #[arg(long)]
    out: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
#[derive(Serialize)]
struct Parameters {
    search_radius: u32,
    prime_bound: u32,
    singular_power_bound: u64,
    sample_radius: u32,
    samples: u32,
    seed: u64,
}
#[derive(Serialize)]
struct Candidate {
    polynomial: Certificate,
    polynomial_sha256: String,
    alpha: f64,
    mean_log_norm: f64,
    score: f64,
}
#[derive(Serialize)]
struct Report {
    schema: &'static str,
    model: &'static str,
    parameters: Parameters,
    baseline: Certificate,
    candidates: Vec<Candidate>,
    selected_sha256: String,
    complete_nfs: bool,
}
fn vectors(baseline: &Certificate, radius: u32) -> Result<Vec<Certificate>> {
    let [a, b] = baseline
        .lattice_basis
        .clone()
        .map(|v| -> Result<Vector> { Ok([integer(&v[0])?, integer(&v[1])?]) });
    let (a, b) = (a?, b?);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let p = BigUint::parse_bytes(baseline.characteristic.as_bytes(), 16).ok_or("invalid field")?;
    let radius = i64::from(radius);
    for i in -radius..=radius {
        for j in -radius..=radius {
            let mut u = &a[0] * i + &b[0] * j;
            let mut v = &a[1] * i + &b[1] * j;
            if v.is_negative() {
                u = -u;
                v = -v;
            }
            if !v.is_positive()
                || u.bits() > 256
                || v.bits() > 256
                || gcd(u.magnitude().clone(), v.magnitude().clone()) != BigUint::one()
                || !seen.insert((u.clone(), v.clone()))
            {
                continue;
            }
            let mut candidate = baseline.clone();
            let g = [
                BigInt::from(baseline.quadratic_constant) * &v,
                u.clone(),
                v.clone(),
            ];
            if candidate.g != g.clone().map(|x| x.to_str_radix(10)) {
                let wide = g.iter().any(|x| x.bits() > 128);
                candidate.schema = if wide {
                    LATTICE_WIDE_SCHEMA
                } else {
                    LATTICE_SCHEMA
                }
                .into();
                candidate.method = if wide {
                    LATTICE_WIDE_METHOD
                } else {
                    LATTICE_METHOD
                }
                .into();
                candidate.g = g.map(|x| x.to_str_radix(10));
            }
            let n = (&u * &u - BigInt::from(2 * baseline.quadratic_constant) * &v * &v)
                .magnitude()
                .clone();
            if &n % &p != BigUint::zero() || &n / &p > BigUint::from(MAX_INDEX) {
                continue;
            }
            candidate.resultant = (&n * &n).to_str_radix(10);
            candidate.verify()?;
            out.push(candidate);
        }
    }
    Ok(out)
}
fn points(radius: u32, count: u32, seed: u64) -> Vec<(i64, u64)> {
    let mut rng = SplitMix64::new(seed);
    let mut points = Vec::with_capacity(count as usize);
    while points.len() < count as usize {
        let a = (rng.next_u64() % (2 * u64::from(radius) + 1)) as i64 - i64::from(radius);
        let b = 1 + rng.next_u64() % u64::from(radius);
        let (mut x, mut y) = (a.unsigned_abs(), b);
        while y != 0 {
            (x, y) = (y, x % y);
        }
        if x == 1 {
            points.push((a, b));
        }
    }
    points
}
fn residues(g: &[BigInt; 3], modulus: u64) -> [u64; 3] {
    g.each_ref()
        .map(|x| residue(x, &BigUint::from(modulus)).to_u64().unwrap())
}
fn value(g: [u64; 3], x: u64, q: u64) -> u64 {
    ((g[2] * x + g[1]) % q * x + g[0]) % q
}
fn roots(g: [u64; 3], p: u64) -> Result<Vec<u64>> {
    if p == 2 {
        return Ok((0..2).filter(|&x| value(g, x, p) == 0).collect());
    }
    if g[2] == 0 {
        return Ok(vec![0]);
    }
    let d = (g[1] * g[1] + p - (4 * g[0] * g[2] % p)) % p;
    let Some(square) = factor_base::square_root(d, p)? else {
        return Ok(Vec::new());
    };
    let inverse = factor_base::power(2 * g[2] % p, p - 2, p);
    let mut result = vec![
        ((p - g[1] + square) % p) * inverse % p,
        ((p - g[1] + p - square) % p) * inverse % p,
    ];
    result.sort_unstable();
    result.dedup();
    Ok(result)
}
/// E[v_p(F)] for primitive pairs: regular roots have their complete Hensel
/// tail; singular affine roots are lifted only through POWER_BOUND.
fn local(g: &[BigInt; 3], prime: u32, control: &Control) -> Result<f64> {
    let p = u64::from(prime);
    let coefficients = residues(g, p);
    let mut simple = 0u64;
    let mut singular = Vec::new();
    for x in roots(coefficients, p)? {
        if !(coefficients[1] + 2 * coefficients[2] * x).is_multiple_of(p) {
            simple += 1;
        } else {
            singular.push(x);
        }
    }
    // The infinity chart has x divisible by p. For our primitive [cv,u,v]
    // family an infinity root always has nonzero derivative u modulo p.
    if coefficients[2] == 0 {
        if coefficients[1] == 0 {
            return Err("nonprimitive scoring polynomial".into());
        }
        simple += 1;
    }
    let mut expected = simple as f64 * p as f64 / ((p * p - 1) as f64);
    let mut q = p;
    while !singular.is_empty() {
        control.check()?;
        expected += singular.len() as f64 / ((q / p * (p + 1)) as f64);
        if q > POWER_BOUND / p {
            break;
        }
        let next = q * p;
        let coefficients = residues(g, next);
        let mut lifted = Vec::new();
        for x in singular {
            for digit in 0..p {
                let root = x + digit * q;
                if value(coefficients, root, next) == 0 {
                    lifted.push(root);
                }
            }
        }
        q = next;
        singular = lifted;
    }
    Ok(expected)
}

#[cfg(test)]
mod tests;
fn score(
    polynomial: Certificate,
    primes: &[u32],
    points: &[(i64, u64)],
    control: &Control,
) -> Result<Candidate> {
    let [a, b, c] = polynomial.g.clone().map(|x| integer(&x));
    let g = [a?, b?, c?];
    let mut alpha = 0f64;
    for &p in primes {
        control.check()?;
        alpha += (f64::from(p).ln()) * (1.0 / f64::from(p - 1) - local(&g, p, control)?);
    }
    let mut total = 0f64;
    for &(a, b) in points {
        let a = BigInt::from(a);
        let b = BigInt::from(b);
        let norm = &g[2] * &a * &a - &g[1] * a * &b + &g[0] * &b * &b;
        if norm.is_zero() {
            return Err("zero quadratic norm in quality sample".into());
        }
        total += norm
            .magnitude()
            .to_f64()
            .ok_or("sample norm is too large")?
            .ln();
    }
    let mean_log_norm = total / points.len() as f64;
    let score = mean_log_norm + alpha;
    if !score.is_finite() {
        return Err("nonfinite polynomial quality score".into());
    }
    Ok(Candidate {
        polynomial_sha256: polynomial.digest()?,
        polynomial,
        alpha,
        mean_log_norm,
        score,
    })
}
pub(in crate::sieve) fn run(args: Args) -> Result<()> {
    if args.out == args.report || args.out.try_exists()? || args.report.try_exists()? {
        return Err("polynomial/report destinations must be distinct new files".into());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let control = Control::new(Instant::now() + Duration::from_secs(args.seconds), stop);
    let baseline = Certificate::for_curve(&args.curve)?;
    let primes = factor_base::primes(args.prime_bound)?;
    let points = points(args.sample_radius, args.samples, args.seed);
    let mut candidates = Vec::new();
    for polynomial in vectors(&baseline, args.search_radius)? {
        control.check()?;
        candidates.push(score(polynomial, &primes, &points, &control)?);
    }
    let best = candidates
        .iter()
        .min_by(|a, b| {
            a.score
                .total_cmp(&b.score)
                .then(a.polynomial_sha256.cmp(&b.polynomial_sha256))
        })
        .ok_or("no admissible lattice polynomial candidates")?;
    let chosen = best.polynomial.clone();
    let selected_sha256 = best.polynomial_sha256.clone();
    let best_score = best.score;
    let report = Report {
        schema: "ecdlp-participant/sieve-polynomial-search/v1",
        model: "mean-log-quadratic-norm-plus-projective-alpha/v1",
        parameters: Parameters {
            search_radius: args.search_radius,
            prime_bound: args.prime_bound,
            singular_power_bound: POWER_BOUND,
            sample_radius: args.sample_radius,
            samples: args.samples,
            seed: args.seed,
        },
        baseline,
        candidates,
        selected_sha256: selected_sha256.clone(),
        complete_nfs: false,
    };
    control.check()?;
    crate::save_new(&args.report, &report)?;
    control.check()?;
    crate::save_new(&args.out, &chosen)?;
    println!(
        "{}",
        serde_json::json!({"curve":args.curve,"candidates":report.candidates.len(),"selected_sha256":selected_sha256,
        "score":best_score,"complete_nfs":false,"heuristic":true})
    );
    Ok(())
}
