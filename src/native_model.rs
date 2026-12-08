//! Curve models and verified automorphisms for the fixed-width rho engine.
use crate::{
    general::{Group, Point},
    Result,
};
use ecdlp_core::{big_weierstrass::BigPoint, curves::CurveId};
use num_bigint::BigUint;
use num_traits::{One, Zero};

#[derive(Clone)]
pub struct Model {
    pub group: Group,
    pub target: Point,
    pub p: BigUint,
    pub n: BigUint,
    pub a: BigUint,
    pub b: BigUint,
    pub generator: (BigUint, BigUint),
    pub q: (BigUint, BigUint),
    ed_scale: Option<BigUint>,
    pub tate: Option<crate::pairing::Supersingular>,
}
fn sub(a: &BigUint, b: &BigUint, p: &BigUint) -> BigUint {
    (a + p - b) % p
}
impl Model {
    pub fn new(id: CurveId, target: &Point) -> Result<Self> {
        let group = Group::for_curve(id);
        group.validate(target)?;
        match &group {
            Group::Ed448 | Group::FourQ => Err(
                "this curve uses the generic native CPU backend; select --backend generic or auto"
                    .into(),
            ),
            Group::Big(c) => {
                let Point::Big(BigPoint::Affine(x, y)) = target else {
                    return Err("invalid Weierstrass target".into());
                };
                Ok(Self {
                    p: c.p.clone(),
                    n: c.n.clone(),
                    a: c.a.clone(),
                    b: c.b.clone(),
                    generator: (c.gx.clone(), c.gy.clone()),
                    q: (x.clone(), y.clone()),
                    ed_scale: None,
                    tate: None,
                    group,
                    target: target.clone(),
                })
            }
            Group::Ed => {
                // Edwards a=-1,d=-121665/121666 -> Montgomery B*v²=u³+A*u²+u,
                // A=486662, B=-486664. xW=(u+A/3)/B and yW=v/B.
                let p = (BigUint::one() << 255usize) - 19u32;
                let a_m = BigUint::from(486662u32);
                let b_m = &p - 486664u32;
                let i3 = BigUint::from(3u32).modinv(&p).ok_or("inverse of three")?;
                let ib = b_m.modinv(&p).ok_or("Montgomery model scale")?;
                let a = sub(&BigUint::one(), &(&a_m * &a_m * &i3 % &p), &p) * &ib * &ib % &p;
                let b = sub(
                    &(BigUint::from(2u32) * &a_m * &a_m * &a_m * &i3 * &i3 * &i3 % &p),
                    &(&a_m * &i3 % &p),
                    &p,
                ) * &ib
                    * &ib
                    * &ib
                    % &p;
                let generator = ed_to_weierstrass(&group.generator(), &p, &a_m, &ib)?;
                let q = ed_to_weierstrass(target, &p, &a_m, &ib)?;
                Ok(Self {
                    n: group.order(),
                    group,
                    target: target.clone(),
                    p,
                    a,
                    b,
                    generator,
                    q,
                    ed_scale: Some(ib),
                    tate: None,
                })
            }
        }
    }
    pub fn encode_reference(&self, q: &Point) -> Result<Option<(BigUint, BigUint)>> {
        if let Some(tate) = &self.tate {
            return Ok(tate.apply(q)?.map(|f| (f.re, f.im)));
        }
        match q {
            Point::Big(BigPoint::Inf) => Ok(None),
            Point::Big(BigPoint::Affine(x, y)) => Ok(Some((x.clone(), y.clone()))),
            Point::Ed(p) if *p == curve25519_dalek::edwards::EdwardsPoint::default() => Ok(None),
            Point::Ed(_) => Ok(Some(ed_to_weierstrass(
                q,
                &self.p,
                &486662u32.into(),
                self.ed_scale.as_ref().ok_or("missing Edwards scale")?,
            )?)),
            Point::Ed448(_) | Point::FourQ(_) => {
                Err("point has no prime-field Weierstrass model".into())
            }
        }
    }
    pub fn mov(id: CurveId, target: &Point) -> Result<Self> {
        let mut model = Self::new(id, target)?;
        let tate = crate::pairing::Supersingular::new(id)?;
        let g = tate
            .apply(&model.group.generator())?
            .ok_or("identity Tate generator")?;
        let q = tate.apply(target)?.ok_or("identity Tate target")?;
        model.generator = (g.re, g.im);
        model.q = (q.re, q.im);
        model.tate = Some(tate);
        Ok(model)
    }
    pub fn representation(&self) -> &'static str {
        if self.tate.is_some() {
            "tate-fp2"
        } else {
            "weierstrass"
        }
    }
    pub fn cubic_automorphism(&self) -> Result<Option<(BigUint, BigUint)>> {
        if !self.a.is_zero() || &self.p % 3u32 != BigUint::one() || &self.n % 3u32 != BigUint::one()
        {
            return Ok(None);
        }
        let cube_root = |m: &BigUint| -> Result<BigUint> {
            let e = (m - 1u32) / 3u32;
            for base in 2..256u32 {
                let root = BigUint::from(base).modpow(&e, m);
                if root != BigUint::one() && root.modpow(&3u32.into(), m) == BigUint::one() {
                    return Ok(root);
                }
            }
            Err("could not derive nontrivial cube root".into())
        };
        let beta = cube_root(&self.p)?;
        let l = cube_root(&self.n)?;
        let expected = (
            &self.generator.0 * &beta % &self.p,
            self.generator.1.clone(),
        );
        for lambda in [l.clone(), &l * &l % &self.n] {
            let image = self.group.scale(&self.group.generator(), &lambda);
            if self.encode_reference(&image)? == Some(expected.clone()) {
                return Ok(Some((beta, lambda)));
            }
        }
        Err("endomorphism eigenvalue did not match generator".into())
    }
}
fn ed_to_weierstrass(
    q: &Point,
    p: &BigUint,
    a: &BigUint,
    ib: &BigUint,
) -> Result<(BigUint, BigUint)> {
    let Point::Ed(point) = q else {
        return Err("Edwards point required".into());
    };
    let mut raw = point.compress().to_bytes();
    let sign = (raw[31] >> 7) != 0;
    raw[31] &= 127;
    let y = BigUint::from_bytes_le(&raw);
    let y2 = &y * &y % p;
    let d = (p - 121665u32) * BigUint::from(121666u32).modinv(p).ok_or("Edwards d")? % p;
    let x2 = sub(&y2, &BigUint::one(), p)
        * ((&d * &y2 + 1u32) % p)
            .modinv(p)
            .ok_or("Edwards x denominator")?
        % p;
    let mut x = x2.modpow(&((p + 3u32) / 8u32), p);
    if &x * &x % p != x2 {
        x = x * BigUint::from(2u32).modpow(&((p - 1u32) / 4u32), p) % p;
    }
    if &x * &x % p != x2 {
        return Err("invalid Edwards square root".into());
    }
    if x.bit(0) != sign {
        x = p - x;
    }
    let u = (&y + 1u32)
        * sub(&BigUint::one(), &y, p)
            .modinv(p)
            .ok_or("Edwards identity cannot be mapped")?
        % p;
    let v = &u * x.modinv(p).ok_or("Edwards torsion cannot be mapped")? % p;
    Ok((
        (&u + a * BigUint::from(3u32).modinv(p).ok_or("inverse of three")?) * ib % p,
        v * ib % p,
    ))
}
