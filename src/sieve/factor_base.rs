//! Complete ordinary affine degree-one roots within a bound. Exceptional primes
//! are classified, not represented as ordinary ideals or silently discarded.
use super::polynomial::{self, Certificate as Polynomial};
use crate::Result;
use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SCHEMA: &str = "ecdlp-participant/sieve-factor-base/v1";
const COVERAGE: &str = "ordinary-simple-affine/v1";
const MAX_BOUND: u32 = 1_000_000;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Roots {
    prime: u32,
    roots: Vec<u32>,
}
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Exceptional {
    prime: u32,
    divides_leading_coefficient: bool,
    divides_discriminant: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    ordinary: Vec<Roots>,
    exceptional: Vec<Exceptional>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FactorBase {
    schema: String,
    coverage: String,
    polynomial_sha256: String,
    polynomial: Polynomial,
    bound: u32,
    // Side zero is f, side one is g, from the embedded polynomial certificate.
    sides: [Side; 2],
}

pub(super) fn primes(bound: u32) -> Result<Vec<u32>> {
    if !(2..=MAX_BOUND).contains(&bound) {
        return Err("factor-base bound must be 2–1000000".into());
    }
    let mut composite = vec![false; bound as usize + 1];
    let mut primes = Vec::new();
    for n in 2..=bound as usize {
        if composite[n] {
            continue;
        }
        primes.push(n as u32);
        if n <= bound as usize / n {
            for multiple in (n * n..=bound as usize).step_by(n) {
                composite[multiple] = true;
            }
        }
    }
    Ok(primes)
}
fn reduce(x: &BigInt, p: u32) -> u64 {
    let value = x % p;
    let n = value.magnitude().to_u64().unwrap();
    if value.sign() == num_bigint::Sign::Minus {
        (u64::from(p) - n) % u64::from(p)
    } else {
        n
    }
}
pub(super) fn power(mut a: u64, mut n: u64, p: u64) -> u64 {
    // All operands are reduced; the certified bound makes each product <10^12.
    debug_assert!(p <= u64::from(MAX_BOUND));
    let mut out = 1;
    while n != 0 {
        if n & 1 != 0 {
            out = out * a % p;
        }
        a = a * a % p;
        n >>= 1;
    }
    out
}
pub(super) fn square_root(a: u64, p: u64) -> Result<Option<u64>> {
    if a == 0 {
        return Ok(Some(0));
    }
    if p == 2 {
        return Ok(Some(a));
    }
    if power(a, (p - 1) / 2, p) != 1 {
        return Ok(None);
    }
    if p % 4 == 3 {
        let root = power(a, (p + 1) / 4, p);
        return Ok(Some(root.min(p - root)));
    }
    let s = (p - 1).trailing_zeros();
    let q = (p - 1) >> s;
    let z = (2..p)
        .find(|&z| power(z, (p - 1) / 2, p) == p - 1)
        .ok_or("no Tonelli nonresidue for certified prime")?;
    let mut c = power(z, q, p);
    let mut x = power(a, q.div_ceil(2), p);
    let mut t = power(a, q, p);
    let mut m = s;
    while t != 1 {
        let mut square = t;
        let mut i = 0;
        while square != 1 && i < m {
            square = square * square % p;
            i += 1;
        }
        if i == m || i == 0 {
            return Err("Tonelli square-root invariant failed".into());
        }
        let b = power(c, 1u64 << (m - i - 1), p);
        x = x * b % p;
        c = b * b % p;
        t = t * c % p;
        m = i;
    }
    if x * x % p != a {
        return Err("Tonelli square-root verification failed".into());
    }
    Ok(Some(x.min(p - x)))
}
fn evaluate(poly: &[BigInt], x: u64, p: u32) -> u64 {
    let modulus = u64::from(p);
    poly.iter()
        .rev()
        .fold(0, |value, a| (value * x + reduce(a, p)) % modulus)
}
fn derivative(poly: &[BigInt]) -> Vec<BigInt> {
    poly.iter()
        .enumerate()
        .skip(1)
        .map(|(i, a)| a * BigInt::from(i))
        .collect()
}
fn discriminant(poly: &[BigInt]) -> Result<BigInt> {
    let degree = poly.len() - 1;
    let mut value = polynomial::resultant(poly, &derivative(poly))?;
    if (degree * (degree - 1) / 2) & 1 != 0 {
        value = -value;
    }
    let leading = poly.last().ok_or("empty factor-base polynomial")?;
    if leading.is_zero() || &value % leading != BigInt::zero() {
        return Err("invalid polynomial discriminant division".into());
    }
    Ok(value / leading)
}
fn classify(poly: &[BigInt], disc: &BigInt, prime: u32) -> Exceptional {
    Exceptional {
        prime,
        divides_leading_coefficient: reduce(poly.last().unwrap(), prime) == 0,
        divides_discriminant: reduce(disc, prime) == 0,
    }
}
fn excluded(value: &Exceptional) -> bool {
    value.divides_leading_coefficient || value.divides_discriminant
}

fn roots(side: usize, poly: &[BigInt], disc: &BigInt, prime: u32) -> Result<Vec<u32>> {
    let p = u64::from(prime);
    let mut out = Vec::new();
    if p == 2 {
        out.extend(
            (0..2)
                .filter(|&x| evaluate(poly, x, prime) == 0)
                .map(|x| x as u32),
        );
    } else if side == 0 {
        if p % 8 == 1 {
            // A quadratic nonresidue z has z^((p-1)/2)=-1, so this
            // single exponentiation produces a primitive eighth root.
            let z = (2..p)
                .find(|&z| power(z, (p - 1) / 2, p) == p - 1)
                .ok_or("quartic nonresidue missing")?;
            let t = power(z, (p - 1) / 8, p);
            let other = t * t % p * t % p;
            out.extend([t as u32, (p - t) as u32, other as u32, (p - other) as u32]);
        }
    } else if let Some(d) = square_root(reduce(disc, prime), p)? {
        let inverse = power(2 * reduce(&poly[2], prime) % p, p - 2, p);
        let negative_b = (p - reduce(&poly[1], prime)) % p;
        out.extend([
            ((negative_b + d) * inverse % p) as u32,
            ((negative_b + p - d) * inverse % p) as u32,
        ]);
    }
    out.sort_unstable();
    Ok(out)
}
fn expected_count(side: usize, poly: &[BigInt], disc: &BigInt, prime: u32) -> usize {
    if prime == 2 {
        return (0..2).filter(|&x| evaluate(poly, x, prime) == 0).count();
    }
    if side == 0 {
        return if prime % 8 == 1 { 4 } else { 0 };
    }
    if power(
        reduce(disc, prime),
        (u64::from(prime) - 1) / 2,
        u64::from(prime),
    ) == 1
    {
        2
    } else {
        0
    }
}

impl FactorBase {
    pub(in crate::sieve) fn exceptional_primes(&self, side: usize) -> Vec<u32> {
        self.sides[side]
            .exceptional
            .iter()
            .map(|e| e.prime)
            .collect()
    }
    pub(super) fn load(path: &Path) -> Result<Self> {
        let base: Self = super::read(path)?;
        base.verify()?;
        Ok(base)
    }
    pub(super) fn polynomial(&self) -> &Polynomial {
        &self.polynomial
    }
    pub(super) fn bound(&self) -> u32 {
        self.bound
    }
    pub(super) fn entries(&self, side: usize) -> Vec<(u32, u32)> {
        self.sides[side]
            .ordinary
            .iter()
            .flat_map(|entry| entry.roots.iter().map(move |&root| (entry.prime, root)))
            .collect()
    }
    pub(super) fn construct(polynomial: Polynomial, bound: u32) -> Result<Self> {
        let fields = polynomial.polynomials()?;
        let primes = primes(bound)?;
        let mut sides: [Side; 2] = std::array::from_fn(|_| Side {
            ordinary: Vec::new(),
            exceptional: Vec::new(),
        });
        for (side, (poly, data)) in fields.iter().zip(&mut sides).enumerate() {
            let disc = discriminant(poly)?;
            for &prime in &primes {
                let bad = classify(poly, &disc, prime);
                if excluded(&bad) {
                    data.exceptional.push(bad);
                    continue;
                }
                let roots = roots(side, poly, &disc, prime)?;
                if !roots.is_empty() {
                    data.ordinary.push(Roots { prime, roots });
                }
            }
        }
        Ok(Self {
            schema: SCHEMA.into(),
            coverage: COVERAGE.into(),
            polynomial_sha256: polynomial.digest()?,
            polynomial,
            bound,
            sides,
        })
    }
    pub(super) fn verify(&self) -> Result<()> {
        if self.schema != SCHEMA || self.coverage != COVERAGE {
            return Err("factor-base schema, coverage or polynomial identity mismatch".into());
        }
        let fields = self.polynomial.polynomials()?;
        if self.polynomial_sha256 != self.polynomial.digest()? {
            return Err("factor-base polynomial identity mismatch".into());
        }
        let primes = primes(self.bound)?;
        for (side, (poly, data)) in fields.iter().zip(&self.sides).enumerate() {
            if data.ordinary.len() > primes.len() || data.exceptional.len() > primes.len() {
                return Err("factor-base entry count exceeds rational-prime count".into());
            }
            let disc = discriminant(poly)?;
            let derivative = derivative(poly);
            let (mut ordinary, mut exceptional) = (0, 0);
            for &prime in &primes {
                if data.ordinary.get(ordinary).is_some_and(|x| x.prime < prime)
                    || data
                        .exceptional
                        .get(exceptional)
                        .is_some_and(|x| x.prime < prime)
                {
                    return Err(
                        "factor-base primes are composite, duplicated or out of order".into(),
                    );
                }
                let bad = classify(poly, &disc, prime);
                let entry = data.ordinary.get(ordinary).filter(|x| x.prime == prime);
                let bad_entry = data
                    .exceptional
                    .get(exceptional)
                    .filter(|x| x.prime == prime);
                if excluded(&bad) {
                    if entry.is_some() || bad_entry != Some(&bad) {
                        return Err(
                            "exceptional prime is omitted, misclassified or treated as ordinary"
                                .into(),
                        );
                    }
                    exceptional += 1;
                    continue;
                }
                if bad_entry.is_some() {
                    return Err("ordinary prime incorrectly marked exceptional".into());
                }
                let count = expected_count(side, poly, &disc, prime);
                if entry.map_or(0, |x| x.roots.len()) != count || (count == 0 && entry.is_some()) {
                    return Err("factor base is incomplete or has excess roots".into());
                }
                if let Some(entry) = entry {
                    if entry.roots.windows(2).any(|w| w[0] >= w[1])
                        || entry.roots.iter().any(|&x| {
                            x >= prime
                                || evaluate(poly, u64::from(x), prime) != 0
                                || evaluate(&derivative, u64::from(x), prime) == 0
                        })
                    {
                        return Err(
                            "factor-base root is duplicated, nonreduced, invalid or nonsimple"
                                .into(),
                        );
                    }
                    ordinary += 1;
                }
            }
            if ordinary != data.ordinary.len() || exceptional != data.exceptional.len() {
                return Err(
                    "factor base contains entries beyond its bound or unrecognized primes".into(),
                );
            }
        }
        Ok(())
    }
    fn status(&self) -> serde_json::Value {
        serde_json::json!({"curve":self.polynomial.curve(),"bound":self.bound,"coverage":self.coverage,
            "ordinary_ideals":self.sides.iter().map(|s|s.ordinary.iter().map(|r|r.roots.len()).sum::<usize>()).collect::<Vec<_>>(),
            "exceptional_primes":self.sides.iter().map(|s|s.exceptional.len()).collect::<Vec<_>>(),
            "complete_nfs_factor_base":false})
    }
}
pub(super) fn build(path: &Path, bound: u32, out: &Path) -> Result<()> {
    if out.try_exists()? {
        return Err("factor base already exists; refusing overwrite".into());
    }
    let base = FactorBase::construct(Polynomial::load(path)?, bound)?;
    base.verify()?;
    crate::save_new(out, &base)?;
    println!("{}", base.status());
    println!("Saved verified ordinary roots. Exceptional ideal arithmetic and units remain required before NFS logarithm relations.");
    Ok(())
}
pub(super) fn verify_file(path: &Path) -> Result<()> {
    let base: FactorBase = super::read(path)?;
    base.verify()?;
    println!("{}", base.status());
    Ok(())
}

#[cfg(test)]
mod tests;
