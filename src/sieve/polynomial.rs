//! Native cyclotomic conjugation selection for supersingular Fp² reductions.
//! The selected number fields still need ideals, units, sieving and descent.
use crate::{
    pairing::{Fp2, Supersingular},
    Result,
};
use ecdlp_core::curves::CurveId;
use num_bigint::{BigInt, BigUint, Sign};
use num_traits::{One, Signed, Zero};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SCHEMA: &str = "ecdlp-participant/sieve-fp2-polynomial/v1";
const METHOD: &str = "cyclotomic8-conjugation-gauss-v1";
const LATTICE_SCHEMA: &str = "ecdlp-participant/sieve-fp2-polynomial/v2";
const LATTICE_METHOD: &str = "cyclotomic8-conjugation-lattice-v2";
const LATTICE_WIDE_SCHEMA: &str = "ecdlp-participant/sieve-fp2-polynomial/v3";
const LATTICE_WIDE_METHOD: &str = "cyclotomic8-conjugation-lattice-v3";
const MAX_INDEX: u32 = 65536;
type Vector = [BigInt; 2];
mod search;
pub(super) use search::{run as search, Args as SearchArgs};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Certificate {
    schema: String,
    method: String,
    curve: String,
    characteristic: String,
    subgroup_order: String,
    quadratic_constant: i32,
    sqrt_2c: String,
    // Integer coefficients are signed decimal, ascending powers.
    f: [String; 5],
    g: [String; 3],
    // Common factor coefficients are reduced hex, ascending powers.
    common_factor: [String; 3],
    lattice_basis: [[String; 2]; 2],
    root_in_pairing_field: [String; 2],
    resultant: String,
}

struct Selected {
    p: BigUint,
    c: i32,
    s: BigUint,
    alpha: Fp2,
}

fn dot(a: &Vector, b: &Vector) -> BigInt {
    &a[0] * &b[0] + &a[1] * &b[1]
}
fn norm(a: &Vector) -> BigInt {
    dot(a, a)
}
fn residue(x: &BigInt, p: &BigUint) -> BigUint {
    let modulus = BigInt::from(p.clone());
    let value = (x % &modulus + &modulus) % &modulus;
    value.to_biguint().unwrap()
}
pub(super) fn integer(s: &str) -> Result<BigInt> {
    if s.is_empty() || s.len() > 79 {
        return Err("polynomial integers must be canonical decimal with at most 256 bits".into());
    }
    let value = BigInt::parse_bytes(s.as_bytes(), 10).ok_or("invalid polynomial integer")?;
    if value.to_str_radix(10) != s || value.bits() > 256 {
        return Err("polynomial integers must be canonical decimal with at most 256 bits".into());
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

// Exact Gauss reduction in the lattice u-s*v=0 mod p. Ties round toward zero,
// so a half-integer projection cannot cause a two-cycle.
pub(super) fn gauss(p: &BigUint, s: &BigUint) -> Result<[Vector; 2]> {
    let mut a = [BigInt::from(p.clone()), BigInt::zero()];
    let mut b = [BigInt::from(s.clone()), BigInt::one()];
    for _ in 0..4 * p.bits() + 16 {
        if norm(&b) < norm(&a) {
            std::mem::swap(&mut a, &mut b);
        }
        let denominator = norm(&a);
        let numerator = dot(&a, &b);
        let mut q = numerator.abs() / &denominator;
        if 2 * (numerator.abs() % &denominator) > denominator {
            q += 1;
        }
        if numerator.sign() == Sign::Minus {
            q = -q;
        }
        if q.is_zero() {
            if a[1].is_negative() {
                for x in &mut a {
                    *x = -x.clone();
                }
            }
            return Ok([a, b]);
        }
        for i in 0..2 {
            b[i] -= &q * &a[i];
        }
    }
    Err("Gauss polynomial selection exceeded its iteration bound".into())
}

// Generic fraction-free Sylvester determinant; validation does not trust the
// selector's special-family resultant formula.
pub(super) fn resultant(f: &[BigInt], g: &[BigInt]) -> Result<BigInt> {
    let (m, n) = (f.len() - 1, g.len() - 1);
    let size = m + n;
    let mut matrix = vec![vec![BigInt::zero(); size]; size];
    for (r, row) in matrix.iter_mut().take(n).enumerate() {
        for (i, x) in f.iter().rev().enumerate() {
            row[r + i] = x.clone();
        }
    }
    for (r, row) in matrix.iter_mut().skip(n).enumerate() {
        for (i, x) in g.iter().rev().enumerate() {
            row[r + i] = x.clone();
        }
    }
    let mut previous = BigInt::one();
    let mut sign = BigInt::one();
    for k in 0..size - 1 {
        if matrix[k][k].is_zero() {
            let Some(pivot) = (k + 1..size).find(|&i| !matrix[i][k].is_zero()) else {
                return Ok(BigInt::zero());
            };
            matrix.swap(k, pivot);
            sign = -sign;
        }
        let pivot = matrix[k][k].clone();
        for i in k + 1..size {
            for j in k + 1..size {
                let value = &pivot * &matrix[i][j] - &matrix[i][k] * &matrix[k][j];
                if &value % &previous != BigInt::zero() {
                    return Err("inexact Bareiss resultant division".into());
                }
                matrix[i][j] = value / &previous;
            }
            matrix[i][k] = BigInt::zero();
        }
        previous = pivot;
    }
    Ok(sign * &matrix[size - 1][size - 1])
}
fn evaluate(poly: &[BigInt], point: &Fp2, p: &BigUint) -> Fp2 {
    let mut value = Fp2 {
        re: BigUint::zero(),
        im: BigUint::zero(),
    };
    for coefficient in poly.iter().rev() {
        value = value.multiply(point, p);
        value.re = (&value.re + residue(coefficient, p)) % p;
    }
    value
}

impl Selected {
    /// Pairing a+b*i -> (a+b)+(c*s*b)*X in Fp[X]/(common_factor).
    fn encode(&self, value: &Fp2) -> Result<[BigUint; 2]> {
        if value.re >= self.p || value.im >= self.p {
            return Err("nonreduced Fp2 input".into());
        }
        let b = &self.s * &value.im % &self.p;
        Ok([
            (&value.re + &value.im) % &self.p,
            if self.c < 0 {
                (&self.p - b) % &self.p
            } else {
                b
            },
        ])
    }
    fn decode(&self, value: &[BigUint; 2]) -> Result<Fp2> {
        if value.iter().any(|x| x >= &self.p) {
            return Err("nonreduced polynomial-field input".into());
        }
        Ok(Fp2 {
            re: (&value[0] + &value[1] * &self.alpha.re) % &self.p,
            im: &value[1] * &self.alpha.im % &self.p,
        })
    }
}

fn construct(curve: &str, p: &BigUint, order: &BigUint) -> Result<Certificate> {
    let c = if p % 8u32 == BigUint::from(3u32) {
        -1
    } else if p % 8u32 == BigUint::from(7u32) {
        1
    } else {
        return Err("cyclotomic Fp2 selection requires p=3 or 7 mod 8".into());
    };
    let d = residue(&BigInt::from(2 * c), p);
    let root = d.modpow(&((p + 1u32) >> 2usize), p);
    if &root * &root % p != d {
        return Err("quadratic conjugation parameter has no square root".into());
    }
    let s = root.clone().min(p - &root);
    let basis = gauss(p, &s)?;
    let [u, v] = &basis[0];
    let f = [
        BigInt::one(),
        BigInt::zero(),
        BigInt::zero(),
        BigInt::zero(),
        BigInt::one(),
    ];
    let g = [BigInt::from(c) * v, u.clone(), v.clone()];
    let half = (p + 1u32) >> 1usize;
    let im = &s * &half % p;
    let re = (p - &im) % p;
    Ok(Certificate {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        curve: curve.into(),
        characteristic: p.to_str_radix(16),
        subgroup_order: order.to_str_radix(16),
        quadratic_constant: c,
        sqrt_2c: s.to_str_radix(16),
        f: f.map(|x| x.to_str_radix(10)),
        g: g.map(|x| x.to_str_radix(10)),
        common_factor: [
            residue(&BigInt::from(c), p).to_str_radix(16),
            s.to_str_radix(16),
            "1".into(),
        ],
        lattice_basis: basis.map(|row| row.map(|x| x.to_str_radix(10))),
        root_in_pairing_field: [re.to_str_radix(16), im.to_str_radix(16)],
        resultant: (p * p).to_str_radix(10),
    })
}

impl Certificate {
    pub(super) fn for_curve(curve: &str) -> Result<Self> {
        let reduction =
            Supersingular::new(CurveId::from_str(curve).ok_or("unknown polynomial curve")?)?;
        let certificate = construct(curve, &reduction.p, &reduction.n)?;
        certificate.verify()?;
        Ok(certificate)
    }
    pub(super) fn load(path: &Path) -> Result<Self> {
        let certificate: Self = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
        certificate.verify()?;
        Ok(certificate)
    }
    pub(super) fn curve(&self) -> &str {
        &self.curve
    }
    pub(super) fn polynomials(&self) -> Result<[Vec<BigInt>; 2]> {
        self.verify()?;
        Ok([
            self.f.iter().map(|x| integer(x)).collect::<Result<_>>()?,
            self.g.iter().map(|x| integer(x)).collect::<Result<_>>()?,
        ])
    }
    pub(super) fn digest(&self) -> Result<String> {
        use sha2::{Digest, Sha256};
        Ok(hex::encode(Sha256::digest(serde_json::to_vec(self)?)))
    }
    pub(super) fn pairing_root(&self) -> Result<Fp2> {
        Ok(self.verify()?.alpha)
    }
    fn check(&self, p: &BigUint, order: &BigUint) -> Result<Selected> {
        let narrow = self.schema == LATTICE_SCHEMA && self.method == LATTICE_METHOD;
        let wide = self.schema == LATTICE_WIDE_SCHEMA && self.method == LATTICE_WIDE_METHOD;
        let expanded = narrow || wide;
        if !(expanded || (self.schema == SCHEMA && self.method == METHOD))
            || self.characteristic != p.to_str_radix(16)
            || self.subgroup_order != order.to_str_radix(16)
        {
            return Err("polynomial certificate schema, method or field mismatch".into());
        }
        let c = self.quadratic_constant;
        if !matches!(c, -1 | 1)
            || (c == -1 && p % 8u32 != BigUint::from(3u32))
            || (c == 1 && p % 8u32 != BigUint::from(7u32))
        {
            return Err("invalid conjugation sign or field characteristic".into());
        }
        let s = super::number(&self.sqrt_2c, p)?;
        if s.is_zero() || s > (p - &s) || &s * &s % p != residue(&BigInt::from(2 * c), p) {
            return Err("invalid canonical conjugation square root".into());
        }
        let psi: Vec<_> = self
            .common_factor
            .iter()
            .map(|s| super::number(s, p))
            .collect::<Result<_>>()?;
        if psi != vec![residue(&BigInt::from(c), p), s.clone(), BigUint::one()] {
            return Err("common quadratic factor mismatch".into());
        }
        let discriminant = residue(&(BigInt::from(&s * &s) - BigInt::from(4 * c)), p);
        if discriminant.modpow(&((p - 1u32) >> 1usize), p) != p - 1u32 {
            return Err("common quadratic is reducible over the target prime field".into());
        }
        let a = [
            integer(&self.lattice_basis[0][0])?,
            integer(&self.lattice_basis[0][1])?,
        ];
        let b = [
            integer(&self.lattice_basis[1][0])?,
            integer(&self.lattice_basis[1][1])?,
        ];
        let p_int = BigInt::from(p.clone());
        for vector in [&a, &b] {
            if vector.iter().any(|x| x.abs() > p_int)
                || !residue(&(&vector[0] - BigInt::from(s.clone()) * &vector[1]), p).is_zero()
            {
                return Err("invalid reconstruction lattice vector".into());
            }
        }
        if (&a[0] * &b[1] - &a[1] * &b[0]).abs() != p_int
            || norm(&a).is_zero()
            || norm(&a) > norm(&b)
            || 2 * dot(&a, &b).abs() > norm(&a)
            || 3 * norm(&a).pow(2u32) > 4 * &p_int * &p_int
            || !a[1].is_positive()
            || gcd(a[0].magnitude().clone(), a[1].magnitude().clone()) != BigUint::one()
        {
            return Err("lattice basis is not primitive, reduced and determinant p".into());
        }
        let f: Vec<_> = self.f.iter().map(|s| integer(s)).collect::<Result<_>>()?;
        let g: Vec<_> = self.g.iter().map(|s| integer(s)).collect::<Result<_>>()?;
        // f(X+1) is Eisenstein at 2, proving irreducibility over Q.
        if f != vec![
            BigInt::one(),
            BigInt::zero(),
            BigInt::zero(),
            BigInt::zero(),
            BigInt::one(),
        ] || g[0] != BigInt::from(c) * &g[2]
            || (!expanded && g != vec![BigInt::from(c) * &a[1], a[0].clone(), a[1].clone()])
        {
            return Err("number-field polynomial coefficient mismatch".into());
        }
        if g[2] <= BigInt::zero()
            || gcd(g[1].magnitude().clone(), g[2].magnitude().clone()) != BigUint::one()
            || (expanded && g.iter().any(|x| x.bits() > if wide { 256 } else { 128 }))
        {
            return Err(
                "quadratic coefficients must be primitive, positive-leading and bounded".into(),
            );
        }
        let v = residue(&g[2], p);
        if v.is_zero() || residue(&g[1], p) != &s * &v % p {
            return Err("g is not a nonzero scalar multiple of the common factor modulo p".into());
        }
        let d = &g[1] * &g[1] - BigInt::from(4 * c) * &g[2] * &g[2];
        if d.sign() != Sign::Minus && d.magnitude().sqrt().pow(2) == *d.magnitude() {
            return Err("quadratic polynomial is reducible over the rationals".into());
        }
        let norm = (&g[1] * &g[1] - BigInt::from(2 * c) * &g[2] * &g[2])
            .magnitude()
            .clone();
        let index = &norm / p;
        if &norm % p != BigUint::zero()
            || index.is_zero()
            || index > BigUint::from(if expanded { MAX_INDEX } else { 1 })
            || gcd(index.clone(), order.clone()) != BigUint::one()
            || resultant(&f, &g)? != BigInt::from(&norm * &norm)
            || self.resultant != (&norm * &norm).to_str_radix(10)
        {
            return Err(
                "number-field resultant has an invalid bounded p-squared multiplier".into(),
            );
        }
        let alpha = Fp2 {
            re: super::number(&self.root_in_pairing_field[0], p)?,
            im: super::number(&self.root_in_pairing_field[1], p)?,
        };
        let half = (p + 1u32) >> 1usize;
        if alpha.im != &s * &half % p
            || alpha.re != (p - &alpha.im) % p
            || alpha.im.is_zero()
            || evaluate(&f, &alpha, p)
                != (Fp2 {
                    re: BigUint::zero(),
                    im: BigUint::zero(),
                })
            || evaluate(&g, &alpha, p)
                != (Fp2 {
                    re: BigUint::zero(),
                    im: BigUint::zero(),
                })
        {
            return Err("invalid field root or common-factor embedding".into());
        }
        let selected = Selected {
            p: p.clone(),
            c,
            s,
            alpha,
        };
        let imaginary = Fp2 {
            re: BigUint::zero(),
            im: BigUint::one(),
        };
        if selected.decode(&selected.encode(&imaginary)?)? != imaginary {
            return Err("pairing-field isomorphism check failed".into());
        }
        Ok(selected)
    }
    fn verify(&self) -> Result<Selected> {
        let id = CurveId::from_str(&self.curve).ok_or("unknown polynomial curve")?;
        let reduction = Supersingular::new(id)?;
        self.check(&reduction.p, &reduction.n)
    }
}

pub(super) fn select(curve: &str, out: &Path) -> Result<()> {
    if out.try_exists()? {
        return Err("polynomial certificate already exists; refusing overwrite".into());
    }
    let certificate = Certificate::for_curve(curve)?;
    crate::save_new(out, &certificate)?;
    println!(
        "Verified native Fp2 conjugation polynomials and field isomorphism: {}",
        out.display()
    );
    println!(
        "Polynomial selection is a component, not a finite-field logarithm or participant proof."
    );
    Ok(())
}
pub(super) fn verify_file(path: &Path) -> Result<()> {
    let certificate: Certificate = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
    certificate.verify()?;
    println!("Valid native polynomial certificate: irreducible common quadratic, reduced lattice, exact resultant and pairing-field isomorphism.");
    Ok(())
}

#[cfg(test)]
mod tests;
