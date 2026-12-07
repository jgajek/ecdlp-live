//! Native MNT4-126 Tate reduction. The target field still needs a TNFS solver.
mod ate;
mod benchmark;
pub(crate) use benchmark::{benchmark, Args as BenchmarkArgs};
mod certificate;
mod field;
use crate::{
    general::{Group, Point},
    Result,
};
pub(crate) use certificate::{create, verify_file, Args};
use ecdlp_core::{big_weierstrass::BigPoint, curves::CurveId};
use field::{Element, Tower, ZERO};
use num_bigint::{BigInt, BigUint};
use num_traits::{One, Zero};

type Point4 = Option<(Element, Element)>;
struct Tate {
    group: Group,
    field: Tower,
    n: BigUint,
    a: BigUint,
    b: BigUint,
    order_fp4: BigUint,
    cofactor: BigUint,
    evaluation: Point4,
}
impl Tate {
    fn parameters(nonresidue: Option<BigUint>) -> Result<Self> {
        let group = Group::for_curve(CurveId::Mnt4126);
        group.validate(&group.generator())?;
        let Group::Big(curve) = &group else {
            unreachable!()
        };
        let p = &curve.p;
        let n = curve.n.clone();
        if p.modpow(&4u32.into(), &n) != BigUint::one()
            || p.modpow(&2u32.into(), &n) == BigUint::one()
            || n <= (4u32 * p.sqrt())
        {
            return Err("invalid MNT4 embedding degree or Hasse uniqueness bound".into());
        }
        let nu = match nonresidue {
            Some(value) => value,
            None => (2..256u32)
                .map(BigUint::from)
                .find(|v| v.modpow(&((p - 1u32) / 2u32), p) == p - 1u32)
                .ok_or("no MNT4 tower nonresidue")?,
        };
        let field = Tower::new(p, &nu)?;
        let trace = BigInt::from(p + 1u32) - BigInt::from(n.clone());
        if &trace * &trace > BigInt::from(4u32 * p) {
            return Err("MNT4 trace exceeds Hasse bound".into());
        }
        let trace2 = &trace * &trace - BigInt::from(2u32 * p);
        let trace4 = &trace2 * &trace2 - BigInt::from(2u32 * p * p);
        let order_fp4 = (BigInt::from(field.size.clone() + 1u32) - trace4)
            .to_biguint()
            .ok_or("negative MNT4 extension curve order")?;
        let square = &n * &n;
        if &order_fp4 % &square != BigUint::zero() || (&order_fp4 / &square) % &n == BigUint::zero()
        {
            return Err("MNT4 r-primary extension order is not r squared".into());
        }
        let (a, b) = (curve.a.clone(), curve.b.clone());
        let cofactor = &order_fp4 / square;
        Ok(Self {
            group,
            field,
            n,
            a,
            b,
            order_fp4,
            cofactor,
            evaluation: None,
        })
    }
    fn new() -> Result<Self> {
        let mut out = Self::parameters(None)?;
        let mut x = ZERO;
        x[1] = out.field.one()[0];
        for candidate in 0..256u32 {
            x[0] = out.field.integer(&candidate.into())[0];
            let rhs = out.field.add(
                out.field.add(
                    out.field.mul(out.field.mul(x, x), x),
                    out.field.mul(out.field.integer(&out.a), x),
                ),
                out.field.integer(&out.b),
            );
            if let Some(y) = out.field.sqrt(rhs)? {
                let point = out.scale4(Some((x, y)), &out.cofactor)?;
                let point = out.add4(out.frobenius4(point), out.neg4(point))?;
                if point.is_some() {
                    out.validate_evaluation(point)?;
                    out.evaluation = point;
                    return Ok(out);
                }
            }
        }
        Err("MNT4 G2 construction exhausted its bounded candidates".into())
    }
    fn neg4(&self, q: Point4) -> Point4 {
        q.map(|(x, y)| (x, self.field.neg(y)))
    }
    fn frobenius4(&self, q: Point4) -> Point4 {
        q.map(|(x, y)| (self.field.frobenius(x), self.field.frobenius(y)))
    }
    fn add4(&self, q: Point4, r: Point4) -> Result<Point4> {
        let (Some((x, y)), Some((u, v))) = (q, r) else {
            return Ok(q.or(r));
        };
        let f = &self.field;
        if x == u && f.add(y, v) == ZERO {
            return Ok(None);
        }
        let (num, den) = if x == u {
            (
                f.add(
                    f.mul(f.integer(&3u32.into()), f.mul(x, x)),
                    f.integer(&self.a),
                ),
                f.add(y, y),
            )
        } else {
            (f.sub(v, y), f.sub(u, x))
        };
        let slope = f.mul(num, f.inverse(den)?);
        let xx = f.sub(f.sub(f.mul(slope, slope), x), u);
        Ok(Some((xx, f.sub(f.mul(slope, f.sub(x, xx)), y))))
    }
    fn scale4(&self, q: Point4, scalar: &BigUint) -> Result<Point4> {
        let mut out = None;
        for bit in (0..scalar.bits()).rev() {
            out = self.add4(out, out)?;
            if scalar.bit(bit) {
                out = self.add4(out, q)?;
            }
        }
        Ok(out)
    }
    fn validate_evaluation(&self, point: Point4) -> Result<()> {
        let (x, y) = point.ok_or("identity MNT4 G2 evaluation")?;
        let f = &self.field;
        let rhs = f.add(
            f.add(f.mul(f.mul(x, x), x), f.mul(f.integer(&self.a), x)),
            f.integer(&self.b),
        );
        if f.mul(y, y) != rhs
            || self.scale4(point, &self.n)?.is_some()
            || self.frobenius4(point) != self.scale4(point, &f.p)?
            || f.frobenius(f.frobenius(x)) != x
            || f.frobenius(f.frobenius(y)) != f.neg(y)
        {
            return Err("MNT4 G2 curve, torsion or Frobenius eigenvalue check failed".into());
        }
        Ok(())
    }
    fn apply(&self, point: &Point, full_denominators: bool) -> Result<Option<Element>> {
        if matches!(point, Point::Big(BigPoint::Inf)) {
            return Ok(None);
        }
        self.group.validate(point)?;
        let Point::Big(BigPoint::Affine(x, y)) = point else {
            return Err("MNT4 Weierstrass input required".into());
        };
        let mut current = Some((x.clone(), y.clone()));
        let input = current.clone();
        let f = &self.field;
        let (mut numerator, mut denominator) = (f.one(), f.one());
        for bit in (0..self.n.bits() - 1).rev() {
            numerator = f.mul(numerator, numerator);
            if full_denominators {
                denominator = f.mul(denominator, denominator);
            }
            let (next, line, vertical) = self.line(current.as_ref(), current.as_ref())?;
            numerator = f.mul(numerator, line);
            if full_denominators {
                denominator = f.mul(denominator, vertical);
            }
            current = next;
            if self.n.bit(bit) {
                let (next, line, vertical) = self.line(current.as_ref(), input.as_ref())?;
                numerator = f.mul(numerator, line);
                if full_denominators {
                    denominator = f.mul(denominator, vertical);
                }
                current = next;
            }
        }
        if current.is_some() || numerator == ZERO {
            return Err("invalid MNT4 Miller input or zero evaluation".into());
        }
        let value = if full_denominators {
            f.mul(numerator, f.inverse(denominator)?)
        } else {
            numerator
        };
        // Validated G2 has x in Fp². Every vertical denominator lies in Fp²*,
        // so the easy exponent p²-1 annihilates it. Check the split result
        // against a full exponent in reference tests.
        let easy = f.mul(f.frobenius(f.frobenius(value)), f.inverse(value)?);
        let result = f.pow(easy, &((&f.p * &f.p + 1u32) / &self.n));
        if result == f.one() || f.pow(result, &self.n) != f.one() {
            return Err("degenerate MNT4 pairing".into());
        }
        Ok(Some(result))
    }
    #[allow(clippy::type_complexity)]
    fn line(
        &self,
        q: Option<&(BigUint, BigUint)>,
        r: Option<&(BigUint, BigUint)>,
    ) -> Result<(Option<(BigUint, BigUint)>, Element, Element)> {
        let f = &self.field;
        let (Some((x, y)), Some((u, v))) = (q, r) else {
            return Ok((q.or(r).cloned(), f.one(), f.one()));
        };
        let (ex, ey) = self.evaluation.ok_or("missing MNT4 G2 evaluation")?;
        let p = &f.p;
        if x == u && (y + v) % p == BigUint::zero() {
            let vertical = f.sub(ex, f.integer(x));
            if vertical == ZERO {
                return Err("MNT4 vertical pole".into());
            }
            return Ok((None, vertical, f.one()));
        }
        let slope = if x == u {
            (3u32 * x * x + &self.a)
                * ((2u32 * y) % p)
                    .modinv(p)
                    .ok_or("MNT4 tangent denominator")?
                % p
        } else {
            ((v + p - y) % p) * ((u + p - x) % p).modinv(p).ok_or("MNT4 line denominator")? % p
        };
        let nx = (&slope * &slope + 2u32 * p - x - u) % p;
        let ny = (&slope * ((x + p - &nx) % p) + p - y) % p;
        let line = f.sub(
            f.sub(ey, f.integer(y)),
            f.mul(f.integer(&slope), f.sub(ex, f.integer(x))),
        );
        Ok((Some((nx.clone(), ny)), line, f.sub(ex, f.integer(&nx))))
    }
}

#[cfg(test)]
mod tests;
