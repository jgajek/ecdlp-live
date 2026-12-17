//! Native reduced Tate pairing for the project's j=1728 supersingular curves.
//! E(Fp)[n] -> roots of unity in Fp²; i²=-1 and psi(x,y)=(-x,i*y).
//! A pairing reduction is not an NFS solver. Its field logarithm remains explicit.
use crate::{
    general::{Group, Point},
    Result,
};
use ecdlp_core::{big_weierstrass::BigPoint, curves::CurveId};
use num_bigint::BigUint;
use num_traits::{One, Zero};
pub(crate) mod mnt4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fp2 {
    pub re: BigUint,
    pub im: BigUint,
}
impl Fp2 {
    pub fn one() -> Self {
        Self {
            re: BigUint::one(),
            im: BigUint::zero(),
        }
    }
    pub fn multiply(&self, b: &Self, p: &BigUint) -> Self {
        let ac = &self.re * &b.re % p;
        let bd = &self.im * &b.im % p;
        Self {
            re: (&ac + p - &bd) % p,
            im: (((&self.re + &self.im) * (&b.re + &b.im) % p) + p * 2u32 - &ac - &bd) % p,
        }
    }
    pub fn pow(&self, e: &BigUint, p: &BigUint) -> Self {
        let mut r = Self::one();
        for bit in (0..e.bits()).rev() {
            r = r.multiply(&r, p);
            if e.bit(bit) {
                r = r.multiply(self, p);
            }
        }
        r
    }
    #[cfg(test)]
    fn inverse(&self, p: &BigUint) -> Self {
        let i = ((&self.re * &self.re + &self.im * &self.im) % p)
            .modinv(p)
            .expect("nonzero Fp2 norm");
        Self {
            re: &self.re * &i % p,
            im: (p - &self.im) * i % p,
        }
    }
}
#[derive(Clone)]
pub struct Supersingular {
    pub p: BigUint,
    pub n: BigUint,
    a: BigUint,
    evaluation: (BigUint, BigUint),
}
impl Supersingular {
    pub fn new(id: CurveId) -> Result<Self> {
        if !matches!(
            id,
            CurveId::Ss36
                | CurveId::Ss52
                | CurveId::Ss68
                | CurveId::Ss128
                | CurveId::Ss192
                | CurveId::Ss224
                | CurveId::Ss256
                | CurveId::Ss320
                | CurveId::Ss384
                | CurveId::Ss512
                | CurveId::Ss512Trapdoor
        ) {
            return Err("native Tate reduction requires a supported SS curve".into());
        }
        let group = Group::for_curve(id);
        let Group::Big(c) = group else { unreachable!() };
        if &c.p % 4u32 != BigUint::from(3u32)
            || c.a != BigUint::one()
            || !c.b.is_zero()
            || (&c.p + 1u32) % &c.n != BigUint::zero()
        {
            return Err("invalid supersingular pairing parameters".into());
        }
        Ok(Self {
            p: c.p,
            n: c.n,
            a: c.a,
            evaluation: (c.gx, c.gy),
        })
    }
    pub fn apply(&self, q: &Point) -> Result<Option<Fp2>> {
        self.miller(q, false)
    }
    fn miller(&self, q: &Point, full_denominators: bool) -> Result<Option<Fp2>> {
        let Point::Big(point) = q else {
            return Err("Weierstrass point required for Tate pairing".into());
        };
        let BigPoint::Affine(qx, qy) = point else {
            return Ok(None);
        };
        let p = &self.p;
        let mut current = Some((qx.clone(), qy.clone()));
        let mut value = Fp2::one();
        for bit in (0..self.n.bits() - 1).rev() {
            value = value.multiply(&value, p);
            let (next, line, vertical) = self.line(current.as_ref(), current.as_ref())?;
            value = value.multiply(&line, p);
            if full_denominators {
                value = self.divide_real(value, &vertical)?;
            }
            current = next;
            if self.n.bit(bit) {
                let (next, line, vertical) =
                    self.line(current.as_ref(), Some(&(qx.clone(), qy.clone())))?;
                value = value.multiply(&line, p);
                if full_denominators {
                    value = self.divide_real(value, &vertical)?;
                }
                current = next;
            }
        }
        if current.is_some() {
            return Err("Tate input is not n-torsion".into());
        }
        // Every omitted vertical factor lies in Fp*. (p²-1)/n is divisible
        // by p-1, so the final exponent annihilates these factors exactly.
        let result = value.pow(&((p * p - 1u32) / &self.n), p);
        if result == Fp2::one() || result.pow(&self.n, p) != Fp2::one() {
            return Err("degenerate or invalid Tate pairing".into());
        }
        Ok(Some(result))
    }
    fn divide_real(&self, value: Fp2, den: &BigUint) -> Result<Fp2> {
        let inverse = den
            .modinv(&self.p)
            .ok_or("Tate evaluation encountered a pole")?;
        Ok(Fp2 {
            re: value.re * &inverse % &self.p,
            im: value.im * &inverse % &self.p,
        })
    }
    #[allow(clippy::type_complexity)]
    fn line(
        &self,
        t: Option<&(BigUint, BigUint)>,
        u: Option<&(BigUint, BigUint)>,
    ) -> Result<(Option<(BigUint, BigUint)>, Fp2, BigUint)> {
        let (Some((x, y)), Some((xx, yy))) = (t, u) else {
            return Ok((t.or(u).cloned(), Fp2::one(), BigUint::one()));
        };
        let p = &self.p;
        let sx = p - &self.evaluation.0;
        if x == xx && (y + yy) % p == BigUint::zero() {
            // The vertical line is an Fp* factor; retain it in the reference
            // path too so final-exponent equivalence can be tested directly.
            let vertical = (&sx + p - x) % p;
            if vertical.is_zero() {
                return Err("Tate vertical pole".into());
            }
            return Ok((
                None,
                Fp2 {
                    re: vertical,
                    im: BigUint::zero(),
                },
                BigUint::one(),
            ));
        }
        let slope = if x == xx {
            (BigUint::from(3u32) * x * x + &self.a) % p
                * ((y + y) % p).modinv(p).ok_or("Tate tangent denominator")?
                % p
        } else {
            (yy + p - y) % p
                * ((xx + p - x) % p)
                    .modinv(p)
                    .ok_or("Tate line denominator")?
                % p
        };
        let nx = (&slope * &slope + p * 2u32 - x - xx) % p;
        let ny = (&slope * ((x + p - &nx) % p) + p - y) % p;
        let real = (p * 2u32 - y - (&slope * ((&sx + p - x) % p) % p)) % p;
        let line = Fp2 {
            re: real,
            im: self.evaluation.1.clone(),
        };
        Ok((Some((nx.clone(), ny)), line, (&sx + p - nx) % p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supersingular_tate_is_nondegenerate_bilinear_and_matches_full_miller() {
        for id in [
            CurveId::Ss36,
            CurveId::Ss52,
            CurveId::Ss68,
            CurveId::Ss128,
            CurveId::Ss192,
            CurveId::Ss224,
            CurveId::Ss256,
            CurveId::Ss320,
            CurveId::Ss384,
            CurveId::Ss512,
            CurveId::Ss512Trapdoor,
        ] {
            let r = Supersingular::new(id).unwrap();
            let group = Group::for_curve(id);
            let g = group.generator();
            let base = r.apply(&g).unwrap().unwrap();
            assert_ne!(base, Fp2::one());
            assert_eq!(base.pow(&r.n, &r.p), Fp2::one());
            assert_eq!(base.multiply(&base.inverse(&r.p), &r.p), Fp2::one());
            for scalar in [2u64, 17, 1234567] {
                let k = BigUint::from(scalar);
                let q = group.scale(&g, &k);
                let mapped = r.apply(&q).unwrap().unwrap();
                assert_eq!(mapped, base.pow(&k, &r.p), "{}", id.as_str());
                assert_eq!(Some(mapped), r.miller(&q, true).unwrap());
            }
            assert_eq!(r.apply(&Point::Big(BigPoint::Inf)).unwrap(), None);
        }
    }
}
