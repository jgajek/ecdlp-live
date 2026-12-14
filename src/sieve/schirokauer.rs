//! Exact full Schirokauer coefficient vectors, not an assumed unit basis.
//! All hot quotient-ring arithmetic is fixed-width Montgomery modulo ell².
use super::polynomial::{self, Certificate as Polynomial};
use crate::{fixed::Field, general::Group, Result};
use crypto_bigint::Uint;
use ecdlp_core::curves::CurveId;
use num_bigint::{BigInt, BigUint};
use num_traits::{One, Signed, Zero};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SCHEMA: &str = "ecdlp-participant/sieve-schirokauer/v1";
const METHOD: &str = "full-unramified-quotient-v1";
const MAX_INPUT: usize = 7;
type Element<const L: usize> = [Uint<L>; 4];

fn residue(x: &BigInt, modulus: &BigUint) -> BigUint {
    let modulus = BigInt::from(modulus.clone());
    ((x % &modulus + &modulus) % &modulus).to_biguint().unwrap()
}
fn class_bound(discriminant: &BigInt, degree: u32) -> BigUint {
    // Minkowski's constant is <1 for these signatures. Every class has an
    // ideal of norm <=M=ceil(sqrt(|Disc(poly)|)). The count is bounded by
    // sum_{m<=M} d_degree(m) <= M*(1+ln M)^(degree-1).
    let d = discriminant.magnitude();
    let mut m = d.sqrt();
    if &m * &m < *d {
        m += 1u32;
    }
    &m * BigUint::from(1 + m.bits()).pow(degree - 1)
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    degree: usize,
    residue_degree: u32,
    exponent: String,
    unit_rank: u32,
    class_number_upper_bound: String,
    full_vector: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Certificate {
    schema: String,
    method: String,
    polynomial_sha256: String,
    polynomial: Polynomial,
    coefficients: Vec<String>,
    sides: [Side; 2],
}

struct Plan {
    order: BigUint,
    polynomials: [Vec<BigInt>; 2],
    degrees: [u32; 2],
    exponents: [BigUint; 2],
    ranks: [u32; 2],
    class_bounds: [BigUint; 2],
}
impl Plan {
    fn new(polynomial: &Polynomial) -> Result<Self> {
        let polynomials = polynomial.polynomials()?;
        // A future polynomial family must supply its own factor-degree and
        // class-number plan; the Phi_8 shortcuts must never silently carry over.
        if polynomials[0].as_slice() != [1.into(), 0.into(), 0.into(), 0.into(), 1.into()] {
            return Err("Schirokauer plan requires the current cyclotomic-eight polynomial".into());
        }
        let order = Group::for_curve(
            CurveId::from_str(polynomial.curve()).ok_or("unknown Schirokauer curve")?,
        )
        .order();
        if order <= BigUint::from(3u32) {
            return Err("unsupported Schirokauer subgroup order".into());
        }
        let f_degree = if &order % 8u32 == BigUint::one() {
            1
        } else {
            2
        };
        let g = &polynomials[1];
        if residue(&g[2], &order).is_zero() {
            return Err("nonmonic leading coefficient is not invertible modulo ell".into());
        }
        let discriminant = &g[1] * &g[1] - BigInt::from(4u32) * &g[0] * &g[2];
        let d = residue(&discriminant, &order);
        if d.is_zero() {
            return Err("Schirokauer modulus ramifies in the quadratic order".into());
        }
        let symbol = d.modpow(&((&order - 1u32) >> 1usize), &order);
        let g_degree = if symbol == BigUint::one() {
            1
        } else if symbol == &order - 1u32 {
            2
        } else {
            return Err("invalid quadratic residue test at the subgroup order".into());
        };
        let degrees = [f_degree, g_degree];
        let exponents = degrees.map(|d| order.pow(d) - 1u32);
        let class_bounds = [
            class_bound(&BigInt::from(256u32), 4),
            class_bound(&discriminant, 2),
        ];
        if class_bounds.iter().any(|h| h >= &order) {
            return Err("class-number bound does not establish coprimality to ell".into());
        }
        Ok(Self {
            order,
            polynomials,
            degrees,
            exponents,
            ranks: [1, u32::from(discriminant.is_positive())],
            class_bounds,
        })
    }
}

struct Ring<const L: usize> {
    scalar: Field<L>,
    modulus: BigUint,
    degree: usize,
    // Monic defining polynomial modulo ell², excluding its leading one.
    coefficients: Element<L>,
}
impl<const L: usize> Ring<L> {
    fn new(poly: &[BigInt], modulus: &BigUint) -> Result<Self> {
        let degree = poly
            .len()
            .checked_sub(1)
            .ok_or("empty Schirokauer polynomial")?;
        if !matches!(degree, 2 | 4) {
            return Err("unsupported Schirokauer polynomial degree".into());
        }
        let scalar = Field::new(modulus);
        let leading = scalar.encode(&residue(&poly[degree], modulus));
        let inverse = scalar
            .inverse(leading)
            .ok_or("noninvertible leading coefficient modulo ell squared")?;
        let mut coefficients = [Uint::ZERO; 4];
        for (i, a) in poly.iter().take(degree).enumerate() {
            coefficients[i] = scalar.mul(scalar.encode(&residue(a, modulus)), inverse);
        }
        Ok(Self {
            scalar,
            modulus: modulus.clone(),
            degree,
            coefficients,
        })
    }
    fn one(&self) -> Element<L> {
        let mut one = [Uint::ZERO; 4];
        one[0] = self.scalar.one;
        one
    }
    fn scale(&self, a: Uint<L>, b: Uint<L>) -> Uint<L> {
        if a == Uint::ZERO || b == Uint::ZERO {
            Uint::ZERO
        } else if a == self.scalar.one {
            b
        } else if a == self.scalar.neg(self.scalar.one) {
            self.scalar.neg(b)
        } else {
            self.scalar.mul(a, b)
        }
    }
    fn reduce(&self, mut values: [Uint<L>; MAX_INPUT]) -> Element<L> {
        for k in (self.degree..MAX_INPUT).rev() {
            let leading = values[k];
            if leading != Uint::ZERO {
                for i in 0..self.degree {
                    values[k - self.degree + i] = self.scalar.sub(
                        values[k - self.degree + i],
                        self.scale(self.coefficients[i], leading),
                    );
                }
            }
        }
        let mut out = [Uint::ZERO; 4];
        out[..self.degree].copy_from_slice(&values[..self.degree]);
        out
    }
    fn encode(&self, poly: &[BigInt]) -> Result<Element<L>> {
        if poly.is_empty() || poly.len() > MAX_INPUT {
            return Err("Schirokauer input requires 1–7 coefficients".into());
        }
        let mut values = [Uint::ZERO; MAX_INPUT];
        for (i, a) in poly.iter().enumerate() {
            values[i] = self.scalar.encode(&residue(a, &self.modulus));
        }
        Ok(self.reduce(values))
    }
    fn multiply(&self, a: &Element<L>, b: &Element<L>) -> Element<L> {
        let mut product = [Uint::ZERO; MAX_INPUT];
        for i in 0..self.degree {
            for j in 0..self.degree {
                product[i + j] = self.scalar.add(product[i + j], self.scale(a[i], b[j]));
            }
        }
        self.reduce(product)
    }
    fn square(&self, a: &Element<L>) -> Element<L> {
        let mut product = [Uint::ZERO; MAX_INPUT];
        for i in 0..self.degree {
            product[2 * i] = self.scalar.add(product[2 * i], self.scalar.square(a[i]));
            for j in i + 1..self.degree {
                let p = self.scale(a[i], a[j]);
                product[i + j] = self.scalar.add(product[i + j], self.scalar.add(p, p));
            }
        }
        self.reduce(product)
    }
    fn power(&self, a: &Element<L>, exponent: &BigUint) -> Element<L> {
        let mut out = self.one();
        for bit in (0..exponent.bits()).rev() {
            out = self.square(&out);
            if exponent.bit(bit) {
                out = self.multiply(&out, a);
            }
        }
        out
    }
    fn map(&self, poly: &[BigInt], exponent: &BigUint, order: &BigUint) -> Result<Vec<BigUint>> {
        let element = self.encode(poly)?;
        let mut power = self.power(&element, exponent);
        power[0] = self.scalar.sub(power[0], self.scalar.one);
        let mut out = Vec::with_capacity(self.degree);
        for x in power.iter().take(self.degree) {
            let value = self.scalar.decode(*x);
            if &value % order != BigUint::zero() {
                return Err(
                    "Schirokauer input is not a unit modulo ell; exact division rejected".into(),
                );
            }
            out.push(value / order);
        }
        Ok(out)
    }
}

struct Context<const L: usize> {
    plan: Plan,
    rings: [Ring<L>; 2],
}
impl<const L: usize> Context<L> {
    fn new(plan: Plan) -> Result<Self> {
        let modulus = &plan.order * &plan.order;
        let rings = [
            Ring::new(&plan.polynomials[0], &modulus)?,
            Ring::new(&plan.polynomials[1], &modulus)?,
        ];
        Ok(Self { plan, rings })
    }
    fn evaluate(&self, input: &[BigInt]) -> Result<[Side; 2]> {
        let mut output = Vec::new();
        for side in 0..2 {
            let vector =
                self.rings[side].map(input, &self.plan.exponents[side], &self.plan.order)?;
            output.push(Side {
                degree: self.rings[side].degree,
                residue_degree: self.plan.degrees[side],
                exponent: self.plan.exponents[side].to_str_radix(16),
                unit_rank: self.plan.ranks[side],
                class_number_upper_bound: self.plan.class_bounds[side].to_str_radix(10),
                full_vector: vector.iter().map(|x| x.to_str_radix(16)).collect(),
            });
        }
        output
            .try_into()
            .map_err(|_| "Schirokauer side count mismatch".into())
    }
    fn vectors(&self, input: &[BigInt]) -> Result<[Vec<String>; 2]> {
        let mut output = Vec::with_capacity(2);
        for side in 0..2 {
            let vector =
                self.rings[side].map(input, &self.plan.exponents[side], &self.plan.order)?;
            output.push(vector.iter().map(|x| x.to_str_radix(16)).collect());
        }
        output
            .try_into()
            .map_err(|_| "Schirokauer side count mismatch".into())
    }
}

// Reuse Montgomery rings and exponent plans across a relation collection.
pub(super) struct Evaluator(Width);
enum Width {
    One(Box<Context<1>>),
    Two(Box<Context<2>>),
    Four(Box<Context<4>>),
    Six(Box<Context<6>>),
    Seven(Box<Context<7>>),
    Eight(Box<Context<8>>),
    Ten(Box<Context<10>>),
    Twelve(Box<Context<12>>),
    Sixteen(Box<Context<16>>),
}
impl Evaluator {
    pub(super) fn new(polynomial: &Polynomial) -> Result<Self> {
        let plan = Plan::new(polynomial)?;
        let width = match (&plan.order * &plan.order)
            .bits()
            .div_ceil(u64::from(crypto_bigint::Word::BITS))
        {
            1 => Width::One(Box::new(Context::new(plan)?)),
            2 => Width::Two(Box::new(Context::new(plan)?)),
            4 => Width::Four(Box::new(Context::new(plan)?)),
            6 => Width::Six(Box::new(Context::new(plan)?)),
            7 => Width::Seven(Box::new(Context::new(plan)?)),
            8 => Width::Eight(Box::new(Context::new(plan)?)),
            10 => Width::Ten(Box::new(Context::new(plan)?)),
            12 => Width::Twelve(Box::new(Context::new(plan)?)),
            16 => Width::Sixteen(Box::new(Context::new(plan)?)),
            _ => return Err("unsupported Schirokauer modular width".into()),
        };
        Ok(Self(width))
    }
    fn evaluate(&self, input: &[BigInt]) -> Result<[Side; 2]> {
        match &self.0 {
            Width::One(ctx) => ctx.evaluate(input),
            Width::Two(ctx) => ctx.evaluate(input),
            Width::Four(ctx) => ctx.evaluate(input),
            Width::Six(ctx) => ctx.evaluate(input),
            Width::Seven(ctx) => ctx.evaluate(input),
            Width::Eight(ctx) => ctx.evaluate(input),
            Width::Ten(ctx) => ctx.evaluate(input),
            Width::Twelve(ctx) => ctx.evaluate(input),
            Width::Sixteen(ctx) => ctx.evaluate(input),
        }
    }
    pub(super) fn vectors(&self, a: i32, b: u32) -> Result<[Vec<String>; 2]> {
        let input = [a.into(), b.into()];
        match &self.0 {
            Width::One(ctx) => ctx.vectors(&input),
            Width::Two(ctx) => ctx.vectors(&input),
            Width::Four(ctx) => ctx.vectors(&input),
            Width::Six(ctx) => ctx.vectors(&input),
            Width::Seven(ctx) => ctx.vectors(&input),
            Width::Eight(ctx) => ctx.vectors(&input),
            Width::Ten(ctx) => ctx.vectors(&input),
            Width::Twelve(ctx) => ctx.vectors(&input),
            Width::Sixteen(ctx) => ctx.vectors(&input),
        }
    }
    pub(super) fn side_vector(&self, side: usize, input: &[BigInt]) -> Result<Vec<String>> {
        if side >= 2 {
            return Err("invalid Schirokauer side".into());
        }
        fn vector<const L: usize>(
            ctx: &Context<L>,
            side: usize,
            input: &[BigInt],
        ) -> Result<Vec<String>> {
            Ok(ctx.rings[side]
                .map(input, &ctx.plan.exponents[side], &ctx.plan.order)?
                .iter()
                .map(|x| x.to_str_radix(16))
                .collect())
        }
        match &self.0 {
            Width::One(ctx) => vector(ctx, side, input),
            Width::Two(ctx) => vector(ctx, side, input),
            Width::Four(ctx) => vector(ctx, side, input),
            Width::Six(ctx) => vector(ctx, side, input),
            Width::Seven(ctx) => vector(ctx, side, input),
            Width::Eight(ctx) => vector(ctx, side, input),
            Width::Ten(ctx) => vector(ctx, side, input),
            Width::Twelve(ctx) => vector(ctx, side, input),
            Width::Sixteen(ctx) => vector(ctx, side, input),
        }
    }
}
fn calculate(polynomial: &Polynomial, input: &[BigInt]) -> Result<[Side; 2]> {
    Evaluator::new(polynomial)?.evaluate(input)
}
impl Certificate {
    fn verify(&self) -> Result<()> {
        if self.schema != SCHEMA || self.method != METHOD {
            return Err("unsupported Schirokauer certificate".into());
        }
        if self.coefficients.is_empty() || self.coefficients.len() > MAX_INPUT {
            return Err("Schirokauer input requires 1–7 coefficients".into());
        }
        let input = self
            .coefficients
            .iter()
            .map(|s| polynomial::integer(s))
            .collect::<Result<Vec<_>>>()?;
        let expected = calculate(&self.polynomial, &input)?;
        if self.polynomial_sha256 != self.polynomial.digest()? || self.sides != expected {
            return Err("Schirokauer identity, exponent, class bound or vector mismatch".into());
        }
        Ok(())
    }
}
pub(super) fn compute(path: &Path, coefficients: Vec<String>, out: &Path) -> Result<()> {
    if out.try_exists()? {
        return Err("Schirokauer certificate already exists; refusing overwrite".into());
    }
    if coefficients.is_empty() || coefficients.len() > MAX_INPUT {
        return Err("Schirokauer input requires 1–7 coefficients".into());
    }
    let polynomial = Polynomial::load(path)?;
    let input = coefficients
        .iter()
        .map(|s| polynomial::integer(s))
        .collect::<Result<Vec<_>>>()?;
    let sides = calculate(&polynomial, &input)?;
    let certificate = Certificate {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        polynomial_sha256: polynomial.digest()?,
        polynomial,
        coefficients,
        sides,
    };
    crate::save_new(out, &certificate)?;
    println!("Saved exact full Schirokauer vectors: {}", out.display());
    println!("These vectors are not a certified unit basis or an NFS logarithm relation.");
    Ok(())
}
pub(super) fn verify_file(path: &Path) -> Result<()> {
    let certificate: Certificate = serde_json::from_str(&crate::protocol::read_bounded(path)?)?;
    certificate.verify()?;
    println!("Valid exact full Schirokauer vectors; unit-basis selection remains separate.");
    Ok(())
}
#[cfg(test)]
mod tests;
