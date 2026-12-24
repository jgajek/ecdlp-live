//! Bounded batched rho over all project groups. Uses native Edwards arithmetic
//! and batch-inverted affine arithmetic for short Weierstrass and FourQ curves.
use curve25519_dalek::{
    constants::ED25519_BASEPOINT_POINT,
    edwards::{CompressedEdwardsY, EdwardsPoint},
    scalar::Scalar,
};
use ecdlp_core::{
    big_weierstrass::{BigPoint, BigWeierstrassCurve, H2cMapKind},
    curves::{CurveId, ALL_CURVES},
    keygen::DerivedPublicKey,
    rho::SplitMix64,
    small_curve::get_small_curve,
};
use num_bigint::BigUint;
use num_traits::{One, Zero};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

const BATCH: usize = 64;
const BRANCHES: usize = 64;
const SHARDS: usize = 64;
const CHECKPOINT_VERSION: &str = "ecdlp-participant/generic-rho/v1";
const FOURQ_NEGATION_VERSION: &str = "ecdlp-participant/generic-fourq-negation/v1";
type Entry = (BigUint, BigUint);
type Shard = Mutex<HashMap<Vec<u8>, Entry>>;

fn reserve_point(count: &AtomicUsize, limit: usize) -> bool {
    let mut current = count.load(Ordering::Relaxed);
    loop {
        if current >= limit {
            return false;
        }
        match count.compare_exchange_weak(
            current,
            current + 1,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return true,
            Err(observed) => current = observed,
        }
    }
}

fn hexnum(s: &str) -> BigUint {
    BigUint::parse_bytes(s.as_bytes(), 16).expect("static curve parameter")
}
fn add(a: &BigUint, b: &BigUint, p: &BigUint) -> BigUint {
    let t = a + b;
    if &t >= p {
        t - p
    } else {
        t
    }
}
fn sub(a: &BigUint, b: &BigUint, p: &BigUint) -> BigUint {
    if a >= b {
        a - b
    } else {
        p - (b - a)
    }
}
fn mul(a: &BigUint, b: &BigUint, p: &BigUint) -> BigUint {
    (a * b) % p
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Point {
    Big(BigPoint),
    Ed(EdwardsPoint),
    Ed448((BigUint, BigUint)),
    FourQ(ecdlp_core::fourq::FourQPoint),
    Char3(Option<crate::char3::Point>),
}
#[derive(Clone)]
pub enum Group {
    Big(Box<BigWeierstrassCurve>),
    Ed,
    Ed448,
    FourQ,
    Char3(&'static crate::char3::Parameters),
}

impl Group {
    pub fn for_curve(id: CurveId) -> Self {
        if id == CurveId::Ed25519 {
            return Self::Ed;
        }
        if id == CurveId::Ed448 {
            return Self::Ed448;
        }
        if id == CurveId::FourQ {
            return Self::FourQ;
        }
        if let Some(c) = BigWeierstrassCurve::for_curve(id) {
            return Self::Big(Box::new(c));
        }
        if let Some(c) = get_small_curve(id) {
            return Self::Big(Box::new(BigWeierstrassCurve {
                id,
                coord_bytes: c.coord_bytes,
                scalar_bytes: c.coord_bytes,
                h2c_map: H2cMapKind::Sswu,
                z_signed: 0,
                h2c_l_bytes: 0,
                p: c.p.into(),
                a: c.a.into(),
                b: c.b.into(),
                n: c.n.into(),
                h: c.cofactor.into(),
                gx: c.gx.into(),
                gy: c.gy.into(),
            }));
        }
        // SEC 2 parameters. Generator coordinates are independently checked against
        // RustCrypto in the tests; upstream remains the proof signer/verifier.
        let (p,a,b,n,gx,gy,width)=match id {
            CurveId::Secp256k1=>("fffffffffffffffffffffffffffffffffffffffffffffffffffffffefffffc2f","0","7","fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141","79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798","483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8",32),
            CurveId::P256=>("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff","ffffffff00000001000000000000000000000000fffffffffffffffffffffffc","5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b","ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551","6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296","4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5",32),
            CurveId::P384=>("fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff","fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000fffffffc","b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef","ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973","aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7","3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f",48),
            _=>unreachable!("catalog curve not covered"),
        };
        Self::Big(Box::new(BigWeierstrassCurve {
            id,
            coord_bytes: width,
            scalar_bytes: width,
            h2c_map: H2cMapKind::Sswu,
            z_signed: 0,
            h2c_l_bytes: 0,
            p: hexnum(p),
            a: hexnum(a),
            b: hexnum(b),
            n: hexnum(n),
            h: BigUint::one(),
            gx: hexnum(gx),
            gy: hexnum(gy),
        }))
    }
    pub fn order(&self) -> BigUint {
        match self {
            Self::Big(c) => c.n.clone(),
            Self::Ed => (BigUint::one() << 252) + hexnum("14def9dea2f79cd65812631a5cf5d3ed"),
            Self::Ed448 => ecdlp_core::ed448::order_l(),
            Self::FourQ => ecdlp_core::fourq::order_n(),
            Self::Char3(p) => p.order(),
        }
    }
    pub fn generator(&self) -> Point {
        match self {
            Self::Big(c) => Point::Big(c.generator()),
            Self::Ed => Point::Ed(ED25519_BASEPOINT_POINT),
            Self::Ed448 => Point::Ed448(ecdlp_core::ed448::basepoint()),
            Self::FourQ => Point::FourQ(ecdlp_core::fourq::basepoint()),
            Self::Char3(p) => Point::Char3(Some(p.generator())),
        }
    }
    fn identity(&self) -> Point {
        match self {
            Self::Big(_) => Point::Big(BigPoint::Inf),
            Self::Ed => Point::Ed(EdwardsPoint::default()),
            Self::Ed448 => Point::Ed448((BigUint::zero(), BigUint::one())),
            Self::FourQ => Point::FourQ((
                (BigUint::zero(), BigUint::zero()),
                (BigUint::one(), BigUint::zero()),
            )),
            Self::Char3(_) => Point::Char3(None),
        }
    }
    pub fn key(&self, q: &Point) -> Vec<u8> {
        match (self, q) {
            (Self::Big(c), Point::Big(BigPoint::Affine(x, y))) => {
                let mut key = vec![if y.bit(0) { 3 } else { 2 }];
                key.extend(c.encode_coord(x));
                key
            }
            (Self::Big(_), Point::Big(BigPoint::Inf)) => vec![0],
            (Self::Ed, Point::Ed(p)) => p.compress().to_bytes().to_vec(),
            (Self::Ed448, Point::Ed448(p)) => ecdlp_core::ed448::encode_point(p).to_vec(),
            (Self::FourQ, Point::FourQ(p)) => ecdlp_core::fourq::encode_point(p).to_vec(),
            (Self::Char3(p), Point::Char3(Some(q))) => q.compressed(p),
            (Self::Char3(_), Point::Char3(None)) => vec![0],
            _ => unreachable!("group point type mismatch"),
        }
    }
    pub(crate) fn decode(&self, key: &[u8]) -> crate::Result<Point> {
        match self {
            Self::Char3(p) => Ok(Point::Char3(Some(p.decode_compressed(key)?))),
            Self::Ed448 => Ok(Point::Ed448(ecdlp_core::ed448::decode_point(key)?)),
            Self::FourQ => Ok(Point::FourQ(ecdlp_core::fourq::decode_point_strict(key)?)),
            Self::Ed => {
                let raw: [u8; 32] = key.try_into().map_err(|_| "bad Edwards encoding length")?;
                let q = CompressedEdwardsY(raw)
                    .decompress()
                    .ok_or("invalid Edwards encoding")?;
                if q.compress().to_bytes() != raw {
                    return Err("noncanonical Edwards encoding".into());
                }
                Ok(Point::Ed(q))
            }
            Self::Big(c) => {
                if key.len() != c.coord_bytes + 1 || !matches!(key[0], 2 | 3) {
                    return Err("invalid SEC1 encoding".into());
                }
                let x = BigUint::from_bytes_be(&key[1..]);
                if x >= c.p {
                    return Err("x out of field".into());
                }
                let rhs = add(
                    &add(
                        &mul(&mul(&x, &x, &c.p), &x, &c.p),
                        &mul(&c.a, &x, &c.p),
                        &c.p,
                    ),
                    &c.b,
                    &c.p,
                );
                let mut y = c.sqrt_mod_p(&rhs).ok_or("point not on curve")?;
                if y.bit(0) != (key[0] == 3) {
                    y = sub(&BigUint::zero(), &y, &c.p);
                }
                let point = Point::Big(BigPoint::Affine(x, y));
                if self.key(&point) != key {
                    return Err("noncanonical SEC1 point".into());
                }
                Ok(point)
            }
        }
    }
    pub fn target(&self, pk: &DerivedPublicKey) -> crate::Result<Point> {
        let expected = match self {
            Self::Big(c) => c.id,
            Self::Ed => CurveId::Ed25519,
            Self::Ed448 => CurveId::Ed448,
            Self::FourQ => CurveId::FourQ,
            Self::Char3(_) => return Err("core public key cannot represent char3".into()),
        };
        if pk.curve_id != expected {
            return Err("public key curve mismatch".into());
        }
        let q = self.decode(&hex::decode(&pk.compressed_hex)?)?;
        self.validate(&q)?;
        Ok(q)
    }
    pub fn validate(&self, q: &Point) -> crate::Result<()> {
        if q == &self.identity() {
            return Err("identity target".into());
        }
        let valid = match (self, q) {
            (Self::Big(c), Point::Big(BigPoint::Affine(x, y))) => {
                c.is_on_curve(x, y) && self.scale(q, &c.n) == self.identity()
            }
            (Self::Ed, Point::Ed(p)) => p.is_torsion_free(),
            (Self::Ed448, Point::Ed448(p)) => {
                let prime = ecdlp_core::ed448::field_p();
                ecdlp_core::ed448::is_on_curve(p, &prime, &(&prime - 39081u32))
                    && self.scale(q, &self.order()) == self.identity()
            }
            (Self::FourQ, Point::FourQ(p)) => ecdlp_core::fourq::is_prime_order_point(p),
            (Self::Char3(p), Point::Char3(Some(q))) => {
                q.on_curve(p) && crate::char3::scalar_mul(*q, &p.order(), p).is_none()
            }
            _ => false,
        };
        if !valid {
            return Err("point outside prime-order subgroup".into());
        }
        Ok(())
    }
    pub fn plus(&self, left: &Point, right: &Point) -> Point {
        match (self, left, right) {
            (Self::Ed, Point::Ed(a), Point::Ed(b)) => Point::Ed(a + b),
            (Self::Ed448, Point::Ed448(a), Point::Ed448(b)) => Point::Ed448(edwards448::plus(a, b)),
            (Self::FourQ, Point::FourQ(a), Point::FourQ(b)) => {
                Point::FourQ(ecdlp_core::fourq::fourq_add(a, b))
            }
            (Self::Char3(p), Point::Char3(a), Point::Char3(b)) => Point::Char3(match (a, b) {
                (Some(a), Some(b)) => crate::char3::add_points(*a, *b, p),
                (Some(a), None) => Some(*a),
                (None, Some(b)) => Some(*b),
                (None, None) => None,
            }),
            (Self::Big(c), Point::Big(a), Point::Big(b)) => Point::Big(affine_add(c, a, b)),
            _ => unreachable!("group point type mismatch"),
        }
    }
    pub fn scale(&self, q: &Point, k: &BigUint) -> Point {
        match (self, q) {
            (Self::Big(c), Point::Big(p)) => Point::Big(projective_mul(c, p, k)),
            (Self::Ed448, Point::Ed448(p)) => Point::Ed448(edwards448::scale(p, k)),
            (Self::FourQ, Point::FourQ(p)) => {
                Point::FourQ(ecdlp_core::fourq::fourq_scalar_mul(p, k))
            }
            (Self::Ed, Point::Ed(p)) => {
                let mut raw = [0u8; 32];
                let bytes = (k % self.order()).to_bytes_le();
                raw[..bytes.len()].copy_from_slice(&bytes);
                Point::Ed(p * Scalar::from_bytes_mod_order(raw))
            }
            (Self::Char3(p), Point::Char3(q)) => {
                Point::Char3(q.and_then(|q| crate::char3::scalar_mul(q, k, p)))
            }
            _ => unreachable!("group point type mismatch"),
        }
    }
    fn selector(&self, q: &Point) -> u64 {
        match q {
            Point::Big(BigPoint::Affine(x, y)) => {
                x.iter_u64_digits().next().unwrap_or(0)
                    ^ y.iter_u64_digits().next().unwrap_or(0).rotate_left(31)
            }
            Point::Big(BigPoint::Inf) => 0,
            Point::Ed(p) => {
                let key = p.compress().to_bytes();
                u64::from_le_bytes(key[..8].try_into().unwrap())
                    ^ u64::from_le_bytes(key[16..24].try_into().unwrap()).rotate_left(31)
            }
            Point::Ed448(_) => {
                let key = self.key(q);
                u64::from_le_bytes(key[..8].try_into().unwrap())
                    ^ u64::from_le_bytes(key[16..24].try_into().unwrap()).rotate_left(31)
            }
            Point::FourQ((_, (y0, y1))) => {
                // FourQ's first two compressed-coordinate words are the low
                // 64 bits of y0 and y1; the x-sign bit is in the final byte.
                y0.iter_u64_digits().next().unwrap_or(0)
                    ^ y1.iter_u64_digits().next().unwrap_or(0).rotate_left(31)
            }
            Point::Char3(Some(q)) => q.selector(match self {
                Self::Char3(p) => p,
                _ => unreachable!("group point type mismatch"),
            }),
            Point::Char3(None) => 0,
        }
    }
}

fn affine_add(c: &BigWeierstrassCurve, a: &BigPoint, b: &BigPoint) -> BigPoint {
    let (BigPoint::Affine(x, y), BigPoint::Affine(u, v)) = (a, b) else {
        return if a == &BigPoint::Inf {
            b.clone()
        } else {
            a.clone()
        };
    };
    let (num, den) = if x == u {
        if add(y, v, &c.p).is_zero() {
            return BigPoint::Inf;
        }
        (
            add(&mul(&3u32.into(), &mul(x, x, &c.p), &c.p), &c.a, &c.p),
            add(y, y, &c.p),
        )
    } else {
        (sub(v, y, &c.p), sub(u, x, &c.p))
    };
    let slope = mul(
        &num,
        &den.modinv(&c.p).expect("nonzero prime field denominator"),
        &c.p,
    );
    let xx = sub(&sub(&mul(&slope, &slope, &c.p), x, &c.p), u, &c.p);
    let yy = sub(&mul(&slope, &sub(x, &xx, &c.p), &c.p), y, &c.p);
    BigPoint::Affine(xx, yy)
}
type Jacobian = (BigUint, BigUint, BigUint);
fn double(c: &BigWeierstrassCurve, j: Jacobian) -> Option<Jacobian> {
    let (x, y, z) = j;
    if y.is_zero() {
        return None;
    }
    let p = &c.p;
    let xx = mul(&x, &x, p);
    let yy = mul(&y, &y, p);
    let yyyy = mul(&yy, &yy, p);
    let zz = mul(&z, &z, p);
    let s = mul(
        &2u32.into(),
        &sub(
            &sub(&mul(&add(&x, &yy, p), &add(&x, &yy, p), p), &xx, p),
            &yyyy,
            p,
        ),
        p,
    );
    let m = add(
        &mul(&3u32.into(), &xx, p),
        &mul(&c.a, &mul(&zz, &zz, p), p),
        p,
    );
    let nx = sub(&mul(&m, &m, p), &add(&s, &s, p), p);
    let ny = sub(
        &mul(&m, &sub(&s, &nx, p), p),
        &mul(&8u32.into(), &yyyy, p),
        p,
    );
    let nz = sub(
        &sub(&mul(&add(&y, &z, p), &add(&y, &z, p), p), &yy, p),
        &zz,
        p,
    );
    Some((nx, ny, nz))
}
fn mixed(c: &BigWeierstrassCurve, j: Option<Jacobian>, q: &BigPoint) -> Option<Jacobian> {
    let BigPoint::Affine(u, v) = q else {
        return j;
    };
    let Some((x, y, z)) = j else {
        return Some((u.clone(), v.clone(), BigUint::one()));
    };
    let p = &c.p;
    let zz = mul(&z, &z, p);
    let h = sub(&mul(u, &zz, p), &x, p);
    let r0 = sub(&mul(v, &mul(&z, &zz, p), p), &y, p);
    if h.is_zero() {
        return if r0.is_zero() {
            double(c, (x, y, z))
        } else {
            None
        };
    }
    let hh = mul(&h, &h, p);
    let i = mul(&4u32.into(), &hh, p);
    let j = mul(&h, &i, p);
    let r = add(&r0, &r0, p);
    let vv = mul(&x, &i, p);
    let nx = sub(&sub(&mul(&r, &r, p), &j, p), &add(&vv, &vv, p), p);
    let ny = sub(
        &mul(&r, &sub(&vv, &nx, p), p),
        &mul(&add(&y, &y, p), &j, p),
        p,
    );
    let nz = sub(
        &sub(&mul(&add(&z, &h, p), &add(&z, &h, p), p), &zz, p),
        &hh,
        p,
    );
    Some((nx, ny, nz))
}
fn projective_mul(c: &BigWeierstrassCurve, q: &BigPoint, k: &BigUint) -> BigPoint {
    let mut acc = None;
    for bit in (0..k.bits()).rev() {
        acc = acc.and_then(|j| double(c, j));
        if k.bit(bit) {
            acc = mixed(c, acc, q);
        }
    }
    let Some((x, y, z)) = acc else {
        return BigPoint::Inf;
    };
    let inv = z.modinv(&c.p).expect("nonzero projective Z");
    let inv2 = mul(&inv, &inv, &c.p);
    BigPoint::Affine(mul(&x, &inv2, &c.p), mul(&y, &mul(&inv, &inv2, &c.p), &c.p))
}

#[derive(Clone)]
struct Walk {
    q: Point,
    a: BigUint,
    b: BigUint,
    steps: u64,
    selector: u64,
}

// In Edwards coordinates -(x,y)=(-x,y). FourQ's canonical encoding uses
// bit 126 of the first nonzero x component to choose between these points.
fn canonicalize_fourq(w: &mut Walk, p: &BigUint, n: &BigUint) {
    let Point::FourQ(((x0, x1), _)) = &mut w.q else {
        unreachable!("FourQ negation requested for another group")
    };
    let sign = if x0.is_zero() {
        x1.bit(126)
    } else {
        x0.bit(126)
    };
    if sign {
        if !x0.is_zero() {
            *x0 = p - &*x0;
        }
        if !x1.is_zero() {
            *x1 = p - &*x1;
        }
        if !w.a.is_zero() {
            w.a = n - &w.a;
        }
        if !w.b.is_zero() {
            w.b = n - &w.b;
        }
    }
}

fn seed_fourq(group: &Group, q: &Point, n: &BigUint, p: &BigUint, rng: &mut SplitMix64) -> Walk {
    let mut w = seed(group, q, n, rng);
    canonicalize_fourq(&mut w, p, n);
    w
}

struct CycleTracker {
    anchor: Walk,
    power: u64,
    length: u64,
}
impl CycleTracker {
    fn new(anchor: Walk) -> Self {
        Self {
            anchor,
            power: 1,
            length: 0,
        }
    }
    fn observe(&mut self, current: &Walk) -> bool {
        self.length += 1;
        if self.anchor.q == current.q {
            return true;
        }
        if self.length == self.power {
            self.anchor = current.clone();
            self.power = self.power.saturating_mul(2);
            self.length = 0;
        }
        false
    }
}
fn random_below(n: &BigUint, rng: &mut SplitMix64) -> BigUint {
    loop {
        let mut bytes = vec![0u8; n.bits().div_ceil(8) as usize];
        for chunk in bytes.chunks_mut(8) {
            let r = rng.next_u64().to_le_bytes();
            chunk.copy_from_slice(&r[..chunk.len()]);
        }
        let bits = n.bits() % 8;
        if bits != 0 {
            *bytes.last_mut().unwrap() &= (1u8 << bits) - 1;
        }
        let x = BigUint::from_bytes_le(&bytes);
        if &x < n {
            return x;
        }
    }
}
fn seed(group: &Group, q: &Point, n: &BigUint, rng: &mut SplitMix64) -> Walk {
    loop {
        let a = random_below(n, rng);
        let b = random_below(n, rng);
        let point = group.plus(&group.scale(&group.generator(), &a), &group.scale(q, &b));
        if point != group.identity() {
            let selector = group.selector(&point);
            return Walk {
                q: point,
                a,
                b,
                steps: 0,
                selector,
            };
        }
    }
}
fn branch(selector: u64) -> usize {
    (selector.wrapping_mul(0x9e3779b97f4a7c15) >> 58) as usize
}
fn batch(
    group: &Group,
    q: &Point,
    n: &BigUint,
    table: &[Walk],
    walks: &mut [Walk],
    rng: &mut SplitMix64,
    fourq_p: Option<&BigUint>,
) -> u64 {
    let indices: Vec<_> = walks.iter().map(|w| branch(w.selector)).collect();
    let next: Vec<Point> = match group {
        Group::Ed | Group::Ed448 => walks
            .iter()
            .zip(&indices)
            .map(|(w, &i)| group.plus(&w.q, &table[i].q))
            .collect(),
        Group::FourQ => fourq_batch::add(walks, table, &indices),
        Group::Char3(p) => {
            let pairs: Vec<_> = walks
                .iter()
                .zip(&indices)
                .map(|(walk, &index)| {
                    let (Point::Char3(Some(left)), Point::Char3(Some(right))) =
                        (&walk.q, &table[index].q)
                    else {
                        unreachable!("characteristic-three walk reached identity")
                    };
                    (*left, *right)
                })
                .collect();
            crate::char3::batch_add(&pairs, p)
                .into_iter()
                .map(Point::Char3)
                .collect()
        }
        Group::Big(c) => {
            let mut prefix = Vec::with_capacity(walks.len());
            let mut diffs = Vec::with_capacity(walks.len());
            let mut product = BigUint::one();
            for (w, &i) in walks.iter().zip(&indices) {
                let (Point::Big(BigPoint::Affine(x, _)), Point::Big(BigPoint::Affine(u, _))) =
                    (&w.q, &table[i].q)
                else {
                    unreachable!()
                };
                let diff = sub(u, x, &c.p);
                if !diff.is_zero() {
                    product = mul(&product, &diff, &c.p);
                }
                prefix.push(product.clone());
                diffs.push(diff);
            }
            let mut inv = product.modinv(&c.p).expect("nonzero batch product");
            let mut points = vec![group.identity(); walks.len()];
            for i in (0..walks.len()).rev() {
                if diffs[i].is_zero() {
                    points[i] = group.plus(&walks[i].q, &table[indices[i]].q);
                    continue;
                }
                let prev = if i == 0 {
                    BigUint::one()
                } else {
                    prefix[i - 1].clone()
                };
                let di = mul(&inv, &prev, &c.p);
                inv = mul(&inv, &diffs[i], &c.p);
                let (Point::Big(BigPoint::Affine(x, y)), Point::Big(BigPoint::Affine(u, v))) =
                    (&walks[i].q, &table[indices[i]].q)
                else {
                    unreachable!()
                };
                let slope = mul(&sub(v, y, &c.p), &di, &c.p);
                let xx = sub(&sub(&mul(&slope, &slope, &c.p), x, &c.p), u, &c.p);
                let yy = sub(&mul(&slope, &sub(x, &xx, &c.p), &c.p), y, &c.p);
                points[i] = Point::Big(BigPoint::Affine(xx, yy));
            }
            points
        }
    };
    let mut operations = walks.len() as u64;
    let mut correction_indices = Vec::new();
    let mut correction_walks = Vec::new();
    for (index, ((w, point), &i)) in walks.iter_mut().zip(next).zip(&indices).enumerate() {
        if point == group.identity() {
            *w = if let Some(p) = fourq_p {
                seed_fourq(group, q, n, p, rng)
            } else {
                seed(group, q, n, rng)
            };
        } else {
            let mut candidate = Walk {
                q: point,
                a: add(&w.a, &table[i].a, n),
                b: add(&w.b, &table[i].b, n),
                steps: w.steps + 1,
                selector: 0,
            };
            if let Some(p) = fourq_p {
                canonicalize_fourq(&mut candidate, p, n);
            }
            candidate.selector = group.selector(&candidate.q);
            if fourq_p.is_some() {
                // Collect same-branch corrections so their doubles share a
                // single GF(p²) inversion, as the main batch does.
                if branch(candidate.selector) == branch(w.selector) {
                    correction_indices.push(index);
                    correction_walks.push(w.clone());
                }
            }
            *w = candidate;
        }
    }
    if let Some(p) = fourq_p {
        if !correction_walks.is_empty() {
            let indices: Vec<_> = (0..correction_walks.len()).collect();
            let doubled = fourq_batch::add(&correction_walks, &correction_walks, &indices);
            operations += doubled.len() as u64;
            for ((index, old), point) in correction_indices
                .into_iter()
                .zip(correction_walks)
                .zip(doubled)
            {
                let w = &mut walks[index];
                if point == group.identity() {
                    *w = seed_fourq(group, q, n, p, rng);
                } else {
                    w.q = point;
                    w.a = add(&old.a, &old.a, n);
                    w.b = add(&old.b, &old.b, n);
                    w.steps = old.steps + 1;
                    canonicalize_fourq(w, p, n);
                    w.selector = group.selector(&w.q);
                }
            }
        }
    }
    operations
}
fn collision(
    group: &Group,
    target: &Point,
    n: &BigUint,
    a: &BigUint,
    b: &BigUint,
    old: &Entry,
) -> Option<BigUint> {
    let den = sub(b, &old.1, n);
    let inverse = den.modinv(n)?;
    let d = mul(&sub(&old.0, a, n), &inverse, n);
    (!d.is_zero() && group.scale(&group.generator(), &d) == *target).then_some(d)
}

pub struct Options<'a> {
    pub threads: usize,
    pub dp_bits: u32,
    pub seed: u64,
    pub seconds: u64,
    pub max_points: usize,
    pub checkpoint: Option<&'a Path>,
}
pub struct Stats {
    pub scalar: Option<BigUint>,
    pub ops: u64,
    pub dps: usize,
    pub compute_ms: u64,
    pub reason: &'static str,
}
#[derive(Serialize, Deserialize)]
struct DiskEntry {
    point: String,
    a: String,
    b: String,
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    curve: String,
    target: String,
    seed: u64,
    dp_bits: u32,
    ops: u64,
    compute_ms: u64,
    entries: Vec<DiskEntry>,
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    snapshot: Snapshot,
    sha256: String,
}
fn save(path: &Path, header: Snapshot, shards: &[Shard]) -> crate::Result<()> {
    let mut snapshot = header;
    for shard in shards {
        for (key, (a, b)) in shard.lock().unwrap().iter() {
            snapshot.entries.push(DiskEntry {
                point: hex::encode(key),
                a: a.to_str_radix(16),
                b: b.to_str_radix(16),
            });
        }
    }
    let sha256 = hex::encode(Sha256::digest(serde_json::to_vec(&snapshot)?));
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let tmp = crate::runtime::sidecar(path, ".json.tmp");
    let mut file = File::create(&tmp)?;
    serde_json::to_writer(&mut file, &Envelope { snapshot, sha256 })?;
    file.flush()?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)?;
    Ok(())
}
fn load(
    path: &Path,
    id: &str,
    group: &Group,
    target: &Point,
    options: &Options<'_>,
    shards: &[Shard],
    schema: &str,
) -> crate::Result<(u64, u64, usize)> {
    if fs::metadata(path)?.len() > 512 * 1024 * 1024 {
        return Err("checkpoint exceeds 512 MiB".into());
    }
    let envelope: Envelope = serde_json::from_reader(std::io::BufReader::new(File::open(path)?))?;
    let s = envelope.snapshot;
    if hex::encode(Sha256::digest(serde_json::to_vec(&s)?)) != envelope.sha256 {
        return Err("checkpoint checksum mismatch".into());
    }
    if s.schema != schema
        || s.curve != id
        || s.target != hex::encode(group.key(target))
        || s.seed != options.seed
        || s.dp_bits != options.dp_bits
    {
        return Err("checkpoint engine, target, seed or dp-bits mismatch".into());
    }
    if s.entries.len() > options.max_points {
        return Err("checkpoint exceeds --max-points".into());
    }
    let n = group.order();
    let mask = (1u64 << options.dp_bits) - 1;
    for e in &s.entries {
        let key = hex::decode(&e.point)?;
        let q = group.decode(&key)?;
        if schema == FOURQ_NEGATION_VERSION && key[31] & 0x80 != 0 {
            return Err("noncanonical FourQ negation checkpoint point".into());
        }
        let selector = group.selector(&q);
        let a = BigUint::parse_bytes(e.a.as_bytes(), 16).ok_or("invalid checkpoint coefficient")?;
        let b = BigUint::parse_bytes(e.b.as_bytes(), 16).ok_or("invalid checkpoint coefficient")?;
        if a >= n || b >= n || selector & mask != 0 {
            return Err("invalid checkpoint record".into());
        }
        if shards[((selector >> options.dp_bits) as usize) & (SHARDS - 1)]
            .lock()
            .unwrap()
            .insert(key, (a, b))
            .is_some()
        {
            return Err("duplicate checkpoint point".into());
        }
    }
    Ok((s.ops, s.compute_ms, s.entries.len()))
}

pub fn solve(id: CurveId, target: &Point, options: Options<'_>) -> crate::Result<Stats> {
    solve_inner(GroupSource::Core(id), target, options, false)
}

pub fn solve_char3(
    params: &'static crate::char3::Parameters,
    target: crate::char3::Point,
    options: Options<'_>,
) -> crate::Result<Stats> {
    solve_inner(
        GroupSource::Char3(params),
        &Point::Char3(Some(target)),
        options,
        false,
    )
}

pub fn solve_bn160(target: BigPoint, options: Options<'_>) -> crate::Result<Stats> {
    solve_inner(GroupSource::Bn160, &Point::Big(target), options, false)
}

pub fn solve_fourq_negating(
    id: CurveId,
    target: &Point,
    options: Options<'_>,
) -> crate::Result<Stats> {
    if id != CurveId::FourQ {
        return Err("FourQ negation solver requires fourq".into());
    }
    solve_inner(GroupSource::Core(id), target, options, true)
}

#[derive(Clone, Copy)]
enum GroupSource {
    Core(CurveId),
    Char3(&'static crate::char3::Parameters),
    Bn160,
}

impl GroupSource {
    fn id(self) -> &'static str {
        match self {
            Self::Core(id) => id.as_str(),
            Self::Char3(p) => p.id,
            Self::Bn160 => crate::bn160::ID,
        }
    }

    fn group(self) -> Group {
        match self {
            Self::Core(id) => Group::for_curve(id),
            Self::Char3(p) => Group::Char3(p),
            Self::Bn160 => Group::Big(Box::new(crate::bn160::curve())),
        }
    }
}

fn solve_inner(
    source: GroupSource,
    target: &Point,
    options: Options<'_>,
    fourq_negation: bool,
) -> crate::Result<Stats> {
    let _checkpoint_lock = crate::runtime::lock_checkpoint(options.checkpoint)?;
    let group = source.group();
    group.validate(target)?;
    if options.threads == 0 || !(1..=30).contains(&options.dp_bits) || options.max_points == 0 {
        return Err("invalid generic solver options".into());
    }
    if target == &group.generator() {
        return Ok(Stats {
            scalar: Some(BigUint::one()),
            ops: 0,
            dps: 0,
            compute_ms: 0,
            reason: "solved",
        });
    }
    let started = Instant::now();
    let n = group.order();
    let fourq_p = fourq_negation.then(ecdlp_core::fourq::field_p);
    let schema = if fourq_negation {
        FOURQ_NEGATION_VERSION
    } else {
        CHECKPOINT_VERSION
    };
    let shards: Vec<Shard> = (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect();
    let (previous_ops, previous_ms, previous_points) =
        if let Some(path) = options.checkpoint.filter(|p| p.exists()) {
            load(path, source.id(), &group, target, &options, &shards, schema)?
        } else {
            (0, 0, 0)
        };
    let ops = AtomicU64::new(previous_ops);
    let count = AtomicUsize::new(previous_points);
    let done = AtomicBool::new(false);
    let memory_limit = AtomicBool::new(false);
    let solution = Mutex::new(None);
    let mut rng = SplitMix64::new(options.seed);
    let table: Vec<_> = (0..BRANCHES)
        .map(|_| seed(&group, target, &n, &mut rng))
        .collect();
    let mask = (1u64 << options.dp_bits) - 1;
    let walk_seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64;
    std::thread::scope(|scope| {
        for tid in 0..options.threads {
            let (
                group,
                n,
                shards,
                table,
                ops,
                count,
                done,
                memory_limit,
                solution,
                options,
                fourq_p,
            ) = (
                &group,
                &n,
                &shards,
                &table,
                &ops,
                &count,
                &done,
                &memory_limit,
                &solution,
                &options,
                fourq_p.as_ref(),
            );
            scope.spawn(move || {
                let mut rng =
                    SplitMix64::new(walk_seed ^ (tid as u64).wrapping_mul(0x9e3779b97f4a7c15));
                // One full scalar combination per worker; random table additions
                // diversify the other starts without hundreds of scalar multiplies.
                let mut current = if let Some(p) = fourq_p {
                    seed_fourq(group, target, n, p, &mut rng)
                } else {
                    seed(group, target, n, &mut rng)
                };
                let mut walks = Vec::with_capacity(BATCH);
                for _ in 0..BATCH {
                    walks.push(current.clone());
                    let t = &table[(rng.next_u64() as usize) & (BRANCHES - 1)];
                    let point = group.plus(&current.q, &t.q);
                    if point == group.identity() {
                        current = if let Some(p) = fourq_p {
                            seed_fourq(group, target, n, p, &mut rng)
                        } else {
                            seed(group, target, n, &mut rng)
                        };
                    } else {
                        current = Walk {
                            selector: 0,
                            q: point,
                            a: add(&current.a, &t.a, n),
                            b: add(&current.b, &t.b, n),
                            steps: 0,
                        };
                        if let Some(p) = fourq_p {
                            canonicalize_fourq(&mut current, p, n);
                        }
                        current.selector = group.selector(&current.q);
                    }
                }
                let mut trackers = fourq_p.map(|_| {
                    walks
                        .iter()
                        .cloned()
                        .map(CycleTracker::new)
                        .collect::<Vec<_>>()
                });
                while !done.load(Ordering::Relaxed) {
                    if started.elapsed() >= Duration::from_secs(options.seconds) {
                        done.store(true, Ordering::Release);
                        break;
                    }
                    let batch_ops = batch(group, target, n, table, &mut walks, &mut rng, fourq_p);
                    ops.fetch_add(batch_ops, Ordering::Relaxed);
                    for (index, w) in walks.iter_mut().enumerate() {
                        if w.selector & mask == 0 {
                            w.steps = 0;
                            let key = group.key(&w.q);
                            let shard = ((w.selector >> options.dp_bits) as usize) & (SHARDS - 1);
                            let mut map = shards[shard].lock().unwrap();
                            if let Some(old) = map.get(&key).cloned() {
                                drop(map);
                                if let Some(d) = collision(group, target, n, &w.a, &w.b, &old) {
                                    *solution.lock().unwrap() = Some(d);
                                    done.store(true, Ordering::Release);
                                    break;
                                }
                                *w = if let Some(p) = fourq_p {
                                    seed_fourq(group, target, n, p, &mut rng)
                                } else {
                                    seed(group, target, n, &mut rng)
                                };
                            } else if reserve_point(count, options.max_points) {
                                map.insert(key, (w.a.clone(), w.b.clone()));
                            } else {
                                memory_limit.store(true, Ordering::Relaxed);
                                done.store(true, Ordering::Release);
                                break;
                            }
                        } else if w.steps > 32 * (1u64 << options.dp_bits) {
                            *w = if let Some(p) = fourq_p {
                                seed_fourq(group, target, n, p, &mut rng)
                            } else {
                                seed(group, target, n, &mut rng)
                            };
                        }
                        if let Some(trackers) = trackers.as_mut() {
                            let tracker = &mut trackers[index];
                            if w.steps == 0 {
                                *tracker = CycleTracker::new(w.clone());
                            } else if tracker.observe(w) {
                                let old = (tracker.anchor.a.clone(), tracker.anchor.b.clone());
                                if let Some(d) = collision(group, target, n, &w.a, &w.b, &old) {
                                    *solution.lock().unwrap() = Some(d);
                                    done.store(true, Ordering::Release);
                                    break;
                                }
                                // Brent detected a fruitless cycle. Double once
                                // outside the r-adding map, then restart tracking.
                                w.q = group.plus(&w.q, &w.q);
                                w.a = add(&w.a, &w.a, n);
                                w.b = add(&w.b, &w.b, n);
                                ops.fetch_add(1, Ordering::Relaxed);
                                if w.q == group.identity() {
                                    *w = seed_fourq(group, target, n, fourq_p.unwrap(), &mut rng);
                                } else {
                                    canonicalize_fourq(w, fourq_p.unwrap(), n);
                                    w.selector = group.selector(&w.q);
                                    w.steps += 1;
                                }
                                *tracker = CycleTracker::new(w.clone());
                            }
                        }
                    }
                }
            });
        }
        let mut reported = Instant::now();
        let mut checkpointed = Instant::now();
        while !done.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            if reported.elapsed() >= Duration::from_secs(10) {
                eprintln!(
                    "[generic {}] {:.1}s | {:.0} ops/s | {} DPs",
                    source.id(),
                    started.elapsed().as_secs_f64(),
                    (ops.load(Ordering::Relaxed) - previous_ops) as f64
                        / started.elapsed().as_secs_f64(),
                    count.load(Ordering::Relaxed)
                );
                reported = Instant::now();
            }
            if checkpointed.elapsed() >= Duration::from_secs(300) {
                if let Some(path) = options.checkpoint {
                    if let Err(e) = save(
                        path,
                        Snapshot {
                            schema: schema.into(),
                            curve: source.id().into(),
                            target: hex::encode(group.key(target)),
                            seed: options.seed,
                            dp_bits: options.dp_bits,
                            ops: ops.load(Ordering::Relaxed),
                            compute_ms: previous_ms + started.elapsed().as_millis() as u64,
                            entries: Vec::new(),
                        },
                        &shards,
                    ) {
                        eprintln!("Checkpoint failed: {e}");
                    }
                }
                checkpointed = Instant::now();
            }
        }
    });
    let scalar = solution.lock().unwrap().clone();
    let compute_ms = previous_ms + started.elapsed().as_millis() as u64;
    if let Some(path) = options.checkpoint {
        if let Err(e) = save(
            path,
            Snapshot {
                schema: schema.into(),
                curve: source.id().into(),
                target: hex::encode(group.key(target)),
                seed: options.seed,
                dp_bits: options.dp_bits,
                ops: ops.load(Ordering::Relaxed),
                compute_ms,
                entries: Vec::new(),
            },
            &shards,
        ) {
            if scalar.is_none() {
                return Err(e);
            }
            eprintln!("Final checkpoint failed; preserving solved proof: {e}");
        }
    }
    Ok(Stats {
        reason: if scalar.is_some() {
            "solved"
        } else if memory_limit.load(Ordering::Relaxed) {
            "point limit"
        } else {
            "time limit"
        },
        scalar,
        ops: ops.load(Ordering::Relaxed),
        dps: count.load(Ordering::Relaxed),
        compute_ms,
    })
}

pub fn catalog() -> serde_json::Value {
    serde_json::json!(ALL_CURVES.iter().map(|s|serde_json::json!({"curve":s.id.as_str(),"bits":s.bits,"backend":match s.id {CurveId::Ecdlp80=>"crandall-80",CurveId::Ecdlp96=>"crandall-96",_ if get_small_curve(s.id).is_some()=>"upstream-small",_=>"generic-rho"},"estimated_rho_log2_ops":Group::for_curve(s.id).order().bits() as f64/2.,"project_estimate":s.expected_rho_ops,"pairing_nfs":false})).collect::<Vec<_>>())
}

#[cfg(test)]
#[path = "general_tests.rs"]
mod tests;

#[path = "general/edwards448.rs"]
mod edwards448;

#[path = "general/fourq_batch.rs"]
mod fourq_batch;
