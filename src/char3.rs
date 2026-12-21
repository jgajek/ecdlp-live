//! Native arithmetic for the site's characteristic-three extension curves.
//!
//! Curve parameters and wire conventions come from the public
//! `grittygrease/ecdlp.live` characteristic-3 specification. This module
//! independently implements the field and group operations in Rust; it does
//! not call the TypeScript worker.

use ecdlp_core::rfc6979::Rfc6979Sha256;
use num_bigint::BigUint;
use num_traits::{One, Zero};
use sha2::{Digest, Sha256};

use crate::Result;

#[allow(
    dead_code,
    reason = "pairing-field primitives are being validated before the pairing is exposed"
)]
mod pairing_field;

#[allow(
    dead_code,
    reason = "reference pairing precedes the native field-log solver"
)]
mod pairing;

const MAX_DEGREE: usize = 163;
const MAX_PRODUCT: usize = 2 * MAX_DEGREE - 1;
const MAX_CUBE_PRODUCT: usize = 3 * MAX_DEGREE - 2;

#[derive(Clone, Copy, Debug)]
pub struct Parameters {
    pub id: &'static str,
    pub m: usize,
    pub k: usize,
    pub c1: u8,
    pub c0: u8,
    pub b: u8,
    pub order_hex: &'static str,
    pub cofactor: u8,
    pub generator_x_hex: &'static str,
    pub generator_y_hex: &'static str,
    pub coord_bytes: usize,
    pub scalar_bytes: usize,
    pub h2c_len: usize,
    pub dst: &'static str,
}

const CHAR3_97: Parameters = Parameters {
    id: "char3-97",
    m: 97,
    k: 12,
    c1: 1,
    c0: 2,
    b: 1,
    order_hex: "7a46e0901f72546f8d3eba717e08644135de41",
    cofactor: 7,
    generator_x_hex: "00f3902a066c25186e135ae614a70238be4c89cc",
    generator_y_hex: "001a0291011561a66dbc44c4bde01e70173b29dc",
    coord_bytes: 20,
    scalar_bytes: 19,
    h2c_len: 36,
    dst: "ECDLP.LIVE-V1-with-CHAR3_97_XMD:SHA-256_TI_RO_",
};

const CHAR3_163: Parameters = Parameters {
    id: "char3-163",
    m: 163,
    k: 59,
    c1: 2,
    c0: 1,
    b: 2,
    order_hex: "51824e66e76a1e71d84f88487f6c97632ff0fdd30a54ed1df8d81266f6adaebe5",
    cofactor: 1,
    generator_x_hex: "00b6a3d9791b9d7f2ee23e0de066dab4918cf00d4f56862f3979caa1bceb076f4b",
    generator_y_hex: "041190ba85e1e8b886157b2c447ef74a9f682ce8228b435c8bacb6c4a13cac9d85",
    coord_bytes: 33,
    scalar_bytes: 33,
    h2c_len: 49,
    dst: "ECDLP.LIVE-V1-with-CHAR3_163_XMD:SHA-256_TI_RO_",
};

pub fn parameters(id: &str) -> Option<&'static Parameters> {
    match id {
        "char3-97" => Some(&CHAR3_97),
        "char3-163" => Some(&CHAR3_163),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field([u8; MAX_DEGREE]);

impl Field {
    pub const ZERO: Self = Self([0; MAX_DEGREE]);

    pub fn small(value: u8) -> Self {
        let mut trits = [0; MAX_DEGREE];
        trits[0] = value % 3;
        Self(trits)
    }

    pub fn from_integer(value: &BigUint, p: &Parameters) -> Result<Self> {
        let mut value = value.clone();
        let mut trits = [0; MAX_DEGREE];
        for trit in trits.iter_mut().take(p.m) {
            *trit = (&value % 3u8).to_u32_digits().first().copied().unwrap_or(0) as u8;
            value /= 3u8;
        }
        if !value.is_zero() {
            return Err(format!("{} field element is out of range", p.id).into());
        }
        Ok(Self(trits))
    }

    pub fn integer(self, p: &Parameters) -> BigUint {
        let mut value = BigUint::zero();
        for &trit in self.0[..p.m].iter().rev() {
            value = value * 3u8 + trit;
        }
        value
    }

    pub fn is_zero(self) -> bool {
        self.0.iter().all(|&x| x == 0)
    }

    pub fn add(self, rhs: Self, p: &Parameters) -> Self {
        let mut out = [0; MAX_DEGREE];
        for (i, value) in out.iter_mut().enumerate().take(p.m) {
            *value = (self.0[i] + rhs.0[i]) % 3;
        }
        Self(out)
    }

    pub fn neg(self, p: &Parameters) -> Self {
        let mut out = [0; MAX_DEGREE];
        for (i, value) in out.iter_mut().enumerate().take(p.m) {
            *value = (3 - self.0[i]) % 3;
        }
        Self(out)
    }

    pub fn sub(self, rhs: Self, p: &Parameters) -> Self {
        self.add(rhs.neg(p), p)
    }

    pub fn mul(self, rhs: Self, p: &Parameters) -> Self {
        let mut product = [0u32; MAX_PRODUCT];
        for i in 0..p.m {
            if self.0[i] == 0 {
                continue;
            }
            for j in 0..p.m {
                product[i + j] += u32::from(self.0[i]) * u32::from(rhs.0[j]);
            }
        }
        // t^m = -c1*t^k - c0 in the site's irreducible trinomial.
        for d in (p.m..(2 * p.m - 1)).rev() {
            let coefficient = product[d] % 3;
            product[d - p.m + p.k] += (3 - coefficient * u32::from(p.c1) % 3) % 3;
            product[d - p.m] += (3 - coefficient * u32::from(p.c0) % 3) % 3;
        }
        let mut out = [0; MAX_DEGREE];
        for i in 0..p.m {
            out[i] = (product[i] % 3) as u8;
        }
        Self(out)
    }

    pub fn square(self, p: &Parameters) -> Self {
        self.mul(self, p)
    }

    pub fn cube(self, p: &Parameters) -> Self {
        // Frobenius is linear over F_3: (sum a_i t^i)^3 = sum a_i t^(3i).
        // Only sparse trinomial reductions remain; no field products occur.
        let mut product = [0u8; MAX_CUBE_PRODUCT];
        for i in 0..p.m {
            product[3 * i] = self.0[i];
        }
        for d in (p.m..(3 * p.m - 2)).rev() {
            let coefficient = product[d] % 3;
            let high = d - p.m + p.k;
            let low = d - p.m;
            product[high] = (product[high] + 3 - coefficient * p.c1 % 3) % 3;
            product[low] = (product[low] + 3 - coefficient * p.c0 % 3) % 3;
        }
        let mut out = [0; MAX_DEGREE];
        out[..p.m].copy_from_slice(&product[..p.m]);
        Self(out)
    }

    pub fn pow(self, exponent: &BigUint, p: &Parameters) -> Self {
        let mut base = self;
        let mut exponent = exponent.clone();
        let mut result = Self::small(1);
        while !exponent.is_zero() {
            if (&exponent & BigUint::one()) == BigUint::one() {
                result = result.mul(base, p);
            }
            exponent >>= 1;
            if !exponent.is_zero() {
                base = base.square(p);
            }
        }
        result
    }

    pub fn inverse(self, p: &Parameters) -> Option<Self> {
        if self.is_zero() {
            return None;
        }
        if p.m == 1 {
            return Some(self);
        }
        // B_k = self^(3^k-1). Doubling uses B_2k = B_k * B_k^(3^k),
        // and extending uses B_(k+1) = B_k^3 * self^2. This needs
        // O(log m) general products plus m cheap Frobenius cubes, then
        // B_(m-1)^3 * self = self^(3^m-2).
        let n = p.m - 1;
        let self_squared = self.square(p);
        let mut b = self_squared;
        let mut k = 1;
        let highest = usize::BITS - 1 - n.leading_zeros();
        for bit in (0..highest).rev() {
            let mut conjugate = b;
            for _ in 0..k {
                conjugate = conjugate.cube(p);
            }
            b = b.mul(conjugate, p);
            k *= 2;
            if (n >> bit) & 1 != 0 {
                b = b.cube(p).mul(self_squared, p);
                k += 1;
            }
        }
        debug_assert_eq!(k, n);
        let candidate = b.cube(p).mul(self, p);
        (self.mul(candidate, p) == Self::small(1)).then_some(candidate)
    }

    pub fn sqrt(self, p: &Parameters) -> Option<Self> {
        // m is odd, so 3^m = 3 mod 4.
        let root = self.pow(&((p.field_size() + 1u8) >> 2), p);
        (root.square(p) == self).then_some(root)
    }

    pub fn sgn0(self, p: &Parameters) -> u8 {
        for &trit in self.0.iter().take(p.m) {
            if trit != 0 {
                return trit & 1;
            }
        }
        0
    }
}

impl Parameters {
    pub fn field_size(&self) -> BigUint {
        BigUint::from(3u8).pow(self.m as u32)
    }

    pub fn order(&self) -> BigUint {
        BigUint::parse_bytes(self.order_hex.as_bytes(), 16).expect("valid curve order")
    }

    pub fn generator(&self) -> Point {
        Point {
            x: Field::from_integer(
                &BigUint::parse_bytes(self.generator_x_hex.as_bytes(), 16).expect("valid x"),
                self,
            )
            .expect("generator x in field"),
            y: Field::from_integer(
                &BigUint::parse_bytes(self.generator_y_hex.as_bytes(), 16).expect("valid y"),
                self,
            )
            .expect("generator y in field"),
        }
    }

    fn xmd_sha256(&self, message: &[u8]) -> Vec<u8> {
        // RFC 9380 section 5.3.1: two digest blocks suffice for both curves.
        let mut dst_prime = self.dst.as_bytes().to_vec();
        dst_prime.push(dst_prime.len() as u8);
        let mut input = Vec::with_capacity(64 + message.len() + 3 + dst_prime.len());
        input.extend_from_slice(&[0u8; 64]);
        input.extend_from_slice(message);
        input.extend_from_slice(&(self.h2c_len as u16).to_be_bytes());
        input.push(0);
        input.extend_from_slice(&dst_prime);
        let b0 = Sha256::digest(&input);
        let mut first = Sha256::new();
        first.update(b0);
        first.update([1]);
        first.update(&dst_prime);
        let b1 = first.finalize();
        let mut output = b1.to_vec();
        if self.h2c_len > 32 {
            let xor: Vec<u8> = b0.iter().zip(b1.iter()).map(|(a, b)| a ^ b).collect();
            let mut second = Sha256::new();
            second.update(xor);
            second.update([2]);
            second.update(&dst_prime);
            output.extend_from_slice(&second.finalize());
        }
        output.truncate(self.h2c_len);
        output
    }

    pub fn hash_to_curve(&self, message: &[u8]) -> Result<(Point, u8)> {
        for counter in 0..=255u8 {
            let mut input = Vec::with_capacity(message.len() + 4);
            input.extend_from_slice(message);
            input.extend_from_slice(&u32::from(counter).to_be_bytes());
            let uniform = self.xmd_sha256(&input);
            let x = Field::from_integer(
                &(BigUint::from_bytes_be(&uniform) % self.field_size()),
                self,
            )?;
            let rhs = x
                .square(self)
                .mul(x, self)
                .sub(x, self)
                .add(Field::small(self.b), self);
            if rhs.is_zero() {
                continue;
            }
            let Some(mut y) = rhs.sqrt(self) else {
                continue;
            };
            if y.sgn0(self) == 1 {
                y = y.neg(self);
            }
            let base = Point { x, y };
            let point = if self.cofactor == 1 {
                Some(base)
            } else {
                scalar_mul(base, &BigUint::from(self.cofactor), self)
            };
            if let Some(point) = point {
                return Ok((point, counter));
            }
        }
        Err(format!("{} hash-to-curve exhausted 256 counters", self.id).into())
    }

    pub fn target(&self, round: u64, randomness: &[u8; 32]) -> Result<(Point, u8)> {
        let mut message = format!("ecdlp.live:v1:round:{round}:").into_bytes();
        message.extend_from_slice(randomness);
        self.hash_to_curve(&message)
    }

    pub fn decode_compressed(&self, encoded: &[u8]) -> Result<Point> {
        if encoded.len() != self.coord_bytes + 1 || !matches!(encoded[0], 2 | 3) {
            return Err(format!("invalid {} compressed point length or prefix", self.id).into());
        }
        let x = Field::from_integer(&BigUint::from_bytes_be(&encoded[1..]), self)?;
        let rhs = x
            .square(self)
            .mul(x, self)
            .sub(x, self)
            .add(Field::small(self.b), self);
        let mut y = rhs.sqrt(self).ok_or("compressed x has no curve y")?;
        let wanted = encoded[0] & 1;
        if y.is_zero() && wanted == 1 {
            return Err("noncanonical sign on zero y".into());
        }
        if y.sgn0(self) != wanted {
            y = y.neg(self);
        }
        let point = Point { x, y };
        if !point.on_curve(self) {
            return Err("decoded point is off curve".into());
        }
        if self.cofactor > 1 && scalar_mul(point, &self.order(), self).is_some() {
            return Err("decoded point is outside prime-order subgroup".into());
        }
        Ok(point)
    }

    pub fn verify_signature(
        &self,
        public_key: Point,
        message: &[u8],
        signature: &[u8],
    ) -> Result<()> {
        if signature.len() != 2 * self.scalar_bytes {
            return Err(format!("invalid {} signature length", self.id).into());
        }
        if !public_key.on_curve(self)
            || (self.cofactor > 1 && scalar_mul(public_key, &self.order(), self).is_some())
        {
            return Err("public key is outside the prime-order subgroup".into());
        }
        let order = self.order();
        let r = BigUint::from_bytes_be(&signature[..self.scalar_bytes]);
        let s = BigUint::from_bytes_be(&signature[self.scalar_bytes..]);
        if r.is_zero() || r >= order || s.is_zero() || s >= order {
            return Err("ECDSA signature scalar out of range".into());
        }
        if s > (&order >> 1) {
            return Err("noncanonical high-s ECDSA signature".into());
        }
        let z = digest_scalar(message, &order);
        let inverse = s.modpow(&(&order - 2u8), &order);
        if (&s * &inverse) % &order != BigUint::one() {
            return Err("ECDSA s has no inverse".into());
        }
        let u1 = (&z * &inverse) % &order;
        let u2 = (&r * &inverse) % &order;
        let point = scalar_mul_projective(self.generator(), &u1, self)
            .add(scalar_mul_projective(public_key, &u2, self), self)
            .affine(self)
            .ok_or("ECDSA verification reached identity")?;
        if point.x.integer(self) % order != r {
            return Err("ECDSA signature does not match the public key".into());
        }
        Ok(())
    }

    pub fn sign_with_scalar(&self, scalar: &BigUint, message: &[u8]) -> Result<Vec<u8>> {
        let order = self.order();
        if scalar.is_zero() || scalar >= &order {
            return Err("private scalar is out of range".into());
        }
        let digest: [u8; 32] = Sha256::digest(message).into();
        let z = digest_scalar(message, &order);
        let mut nonces = Rfc6979Sha256::new(&order, scalar, &digest);
        for _ in 0..64 {
            let nonce = nonces.next_k();
            let Some(point) = scalar_mul(self.generator(), &nonce, self) else {
                continue;
            };
            let r = point.x.integer(self) % &order;
            if r.is_zero() {
                continue;
            }
            let inverse = nonce.modpow(&(&order - 2u8), &order);
            let mut s = (&z + &r * scalar) * inverse % &order;
            if s.is_zero() {
                continue;
            }
            if s > (&order >> 1) {
                s = &order - s;
            }
            let mut signature = vec![0u8; 2 * self.scalar_bytes];
            let rb = r.to_bytes_be();
            let sb = s.to_bytes_be();
            signature[self.scalar_bytes - rb.len()..self.scalar_bytes].copy_from_slice(&rb);
            signature[2 * self.scalar_bytes - sb.len()..].copy_from_slice(&sb);
            return Ok(signature);
        }
        Err("RFC 6979 could not produce a nonzero ECDSA signature".into())
    }
}

fn digest_scalar(message: &[u8], order: &BigUint) -> BigUint {
    let digest = Sha256::digest(message);
    let mut scalar = BigUint::from_bytes_be(&digest);
    if order.bits() < 256 {
        scalar >>= 256 - order.bits();
    }
    scalar % order
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: Field,
    pub y: Field,
}

impl Point {
    pub fn on_curve(self, p: &Parameters) -> bool {
        self.y.square(p)
            == self
                .x
                .square(p)
                .mul(self.x, p)
                .sub(self.x, p)
                .add(Field::small(p.b), p)
    }

    pub fn compressed(self, p: &Parameters) -> Vec<u8> {
        let x = self.x.integer(p).to_bytes_be();
        let mut bytes = vec![0u8; p.coord_bytes + 1];
        bytes[0] = 2 + self.y.sgn0(p);
        bytes[1 + p.coord_bytes - x.len()..].copy_from_slice(&x);
        bytes
    }

    pub fn selector(self, p: &Parameters) -> u64 {
        // Hash the canonical polynomial coefficients directly. Encoding the
        // base-three integer on every rho step would dominate field work.
        self.x.0[..p.m]
            .iter()
            .chain(&self.y.0[..p.m])
            .fold(0xcbf29ce484222325u64, |hash, &trit| {
                (hash ^ u64::from(trit)).wrapping_mul(0x100000001b3)
            })
    }
}

#[derive(Clone, Copy)]
struct Jacobian {
    x: Field,
    y: Field,
    z: Field,
}

impl Jacobian {
    fn identity() -> Self {
        Self {
            x: Field::ZERO,
            y: Field::small(1),
            z: Field::ZERO,
        }
    }

    fn from_affine(point: Point) -> Self {
        Self {
            x: point.x,
            y: point.y,
            z: Field::small(1),
        }
    }

    fn double(self, p: &Parameters) -> Self {
        if self.z.is_zero() || self.y.is_zero() {
            return Self::identity();
        }
        let yy = self.y.square(p);
        let yyyy = yy.square(p);
        let xy = self
            .x
            .add(yy, p)
            .square(p)
            .sub(self.x.square(p), p)
            .sub(yyyy, p);
        let d = xy.add(xy, p);
        let e = self.z.square(p).square(p).neg(p); // 3*x^2 - z^4 = -z^4
        let x = e.square(p).sub(d.add(d, p), p);
        let y = e.mul(d.sub(x, p), p).sub(yyyy.add(yyyy, p), p); // 8 = 2 in characteristic 3
        let z = self.y.mul(self.z, p).add(self.y.mul(self.z, p), p);
        Self { x, y, z }
    }

    fn add(self, rhs: Self, p: &Parameters) -> Self {
        if self.z.is_zero() {
            return rhs;
        }
        if rhs.z.is_zero() {
            return self;
        }
        let z1z1 = self.z.square(p);
        let z2z2 = rhs.z.square(p);
        let u1 = self.x.mul(z2z2, p);
        let u2 = rhs.x.mul(z1z1, p);
        let s1 = self.y.mul(rhs.z.mul(z2z2, p), p);
        let s2 = rhs.y.mul(self.z.mul(z1z1, p), p);
        let h = u2.sub(u1, p);
        let r = s2.sub(s1, p);
        if h.is_zero() {
            return if r.is_zero() {
                self.double(p)
            } else {
                Self::identity()
            };
        }
        let hh = h.square(p);
        let hhh = h.mul(hh, p);
        let v = u1.mul(hh, p);
        let x = r.square(p).sub(hhh, p).sub(v.add(v, p), p);
        let y = r.mul(v.sub(x, p), p).sub(s1.mul(hhh, p), p);
        let z = h.mul(self.z, p).mul(rhs.z, p);
        Self { x, y, z }
    }

    fn affine(self, p: &Parameters) -> Option<Point> {
        let inv = self.z.inverse(p)?;
        let inv2 = inv.square(p);
        Some(Point {
            x: self.x.mul(inv2, p),
            y: self.y.mul(inv2.mul(inv, p), p),
        })
    }
}

pub fn scalar_mul(point: Point, scalar: &BigUint, p: &Parameters) -> Option<Point> {
    scalar_mul_projective(point, scalar, p).affine(p)
}

pub fn add_points(left: Point, right: Point, p: &Parameters) -> Option<Point> {
    Jacobian::from_affine(left)
        .add(Jacobian::from_affine(right), p)
        .affine(p)
}

/// Add affine walks with one field inversion for the entire batch. Equal-x
/// cases use the complete projective formulas, so inverse-point collisions
/// and doublings cannot corrupt a walk.
pub fn batch_add(pairs: &[(Point, Point)], p: &Parameters) -> Vec<Option<Point>> {
    let mut prefix = Vec::with_capacity(pairs.len());
    let mut differences = Vec::with_capacity(pairs.len());
    let mut product = Field::small(1);
    for &(left, right) in pairs {
        let difference = right.x.sub(left.x, p);
        if !difference.is_zero() {
            product = product.mul(difference, p);
        }
        differences.push(difference);
        prefix.push(product);
    }
    let mut inverse = product
        .inverse(p)
        .expect("product of nonzero field elements");
    let mut result = vec![None; pairs.len()];
    for i in (0..pairs.len()).rev() {
        let (left, right) = pairs[i];
        if differences[i].is_zero() {
            result[i] = add_points(left, right, p);
            continue;
        }
        let previous = if i == 0 {
            Field::small(1)
        } else {
            prefix[i - 1]
        };
        let denominator_inverse = inverse.mul(previous, p);
        inverse = inverse.mul(differences[i], p);
        let slope = right.y.sub(left.y, p).mul(denominator_inverse, p);
        let x = slope.square(p).sub(left.x, p).sub(right.x, p);
        let y = slope.mul(left.x.sub(x, p), p).sub(left.y, p);
        result[i] = Some(Point { x, y });
    }
    result
}

fn scalar_mul_projective(point: Point, scalar: &BigUint, p: &Parameters) -> Jacobian {
    let mut result = Jacobian::identity();
    let base = Jacobian::from_affine(point);
    for byte in scalar.to_bytes_be() {
        for bit in (0..8).rev() {
            result = result.double(p);
            if byte & (1 << bit) != 0 {
                result = result.add(base, p);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_F3: Parameters = Parameters {
        id: "test-f3",
        m: 1,
        k: 0,
        c1: 0,
        c0: 1,
        b: 1,
        order_hex: "07",
        cofactor: 1,
        generator_x_hex: "00",
        generator_y_hex: "01",
        coord_bytes: 1,
        scalar_bytes: 1,
        h2c_len: 36,
        dst: "TEST-F3",
    };

    #[test]
    fn official_generators_have_the_declared_prime_order() {
        for p in [&CHAR3_97, &CHAR3_163] {
            let g = p.generator();
            assert!(g.on_curve(p), "{} generator off curve", p.id);
            assert!(scalar_mul(g, &p.order(), p).is_none(), "{} order", p.id);
            let two = scalar_mul(g, &BigUint::from(2u8), p).unwrap();
            assert!(two.on_curve(p));
        }
    }

    #[test]
    fn field_inversion_and_square_root_are_exact() {
        for p in [&CHAR3_97, &CHAR3_163] {
            let a = Field::from_integer(&BigUint::from(0x123456789abcdefu64), p).unwrap();
            assert_eq!(a.mul(a.inverse(p).unwrap(), p), Field::small(1));
            let square = a.square(p);
            assert_eq!(square.sqrt(p).unwrap().square(p), square);
            assert_eq!(a.integer(p), BigUint::from(0x123456789abcdefu64));
        }
    }

    #[test]
    fn frobenius_and_addition_chain_inverse_match_independent_powers() {
        for p in [&TEST_F3, &CHAR3_97, &CHAR3_163] {
            assert_eq!(Field::ZERO.cube(p), Field::ZERO);
            assert!(Field::ZERO.inverse(p).is_none());
            let mut dense = [0u8; MAX_DEGREE];
            for (i, trit) in dense.iter_mut().enumerate().take(p.m) {
                *trit = ((i * i + 7 * i + 1) % 3) as u8;
            }
            for a in [
                Field::small(1),
                Field::small(2),
                Field(dense),
                p.generator().x,
            ] {
                assert_eq!(a.cube(p), a.square(p).mul(a, p), "{} cube", p.id);
                if p.m > 1 {
                    let mut frobenius = a;
                    for _ in 0..p.m {
                        frobenius = frobenius.cube(p);
                    }
                    assert_eq!(frobenius, a, "{} Frobenius period", p.id);
                }
                if !a.is_zero() {
                    let expected = a.pow(&(p.field_size() - 2u8), p);
                    assert_eq!(a.inverse(p), Some(expected), "{} inverse", p.id);
                    assert_eq!(a.mul(expected, p), Field::small(1), "{} product", p.id);
                }
            }
        }
    }

    #[test]
    fn official_generator_derivation_matches_both_curves() {
        for (p, expected_counter) in [(&CHAR3_97, 5), (&CHAR3_163, 0)] {
            let message = format!("ecdlp.live|generator|v1|{}", p.id);
            let (derived, counter) = p.hash_to_curve(message.as_bytes()).unwrap();
            assert_eq!(counter, expected_counter, "{} counter", p.id);
            assert_eq!(derived, p.generator(), "{} generator", p.id);
        }
    }

    #[test]
    fn signed_december_19_targets_match_the_site() {
        let randomness =
            hex::decode("cd2699b6572d689ed3abc7a93e95479da23c9d4de51a3ad272fb80af4b237d56")
                .unwrap();
        let randomness: [u8; 32] = randomness.try_into().unwrap();
        let targets = [
            (&CHAR3_97, "030273f6cc61ec1f7d57e31acd3f4d98b6b1a7de6b"),
            (
                &CHAR3_163,
                "0202debd4fd09e0c6156c773d0b315dcc8afc188481d0ba9bcd3a606961d36f506f0",
            ),
        ];
        for (p, expected) in targets {
            let (target, counter) = p.target(34945012, &randomness).unwrap();
            assert_eq!(counter, 0, "{} target counter", p.id);
            assert_eq!(
                hex::encode(target.compressed(p)),
                expected,
                "{} target",
                p.id
            );
            assert_eq!(
                p.decode_compressed(&hex::decode(expected).unwrap())
                    .unwrap(),
                target,
                "{} strict decode",
                p.id
            );
        }
    }

    #[test]
    fn site_proof_3641_verifies_and_rejects_malleation() {
        let p = &CHAR3_97;
        let public_key = p
            .decode_compressed(&hex::decode("030273f6cc61ec1f7d57e31acd3f4d98b6b1a7de6b").unwrap())
            .unwrap();
        let message = b"ecdlp.live|v1|char3-97|34945012|grittygrease";
        let signature = hex::decode(
            "079e4883606318dfb53ab55ad05a8c12dda0d90d65e1d7291574dca64ba34c8c80de611a8a17",
        )
        .unwrap();
        p.verify_signature(public_key, message, &signature).unwrap();
        assert!(p
            .verify_signature(public_key, b"wrong message", &signature)
            .is_err());
        let mut tampered = signature.clone();
        tampered[0] ^= 1;
        assert!(p.verify_signature(public_key, message, &tampered).is_err());
        let low_s = BigUint::from_bytes_be(&signature[p.scalar_bytes..]);
        let high_s = &p.order() - low_s;
        let mut malleated = signature;
        let high_bytes = high_s.to_bytes_be();
        malleated[p.scalar_bytes..].fill(0);
        malleated[2 * p.scalar_bytes - high_bytes.len()..].copy_from_slice(&high_bytes);
        assert!(p.verify_signature(public_key, message, &malleated).is_err());
    }

    #[test]
    fn rfc6979_signatures_verify_on_both_new_curves() {
        let scalar = BigUint::parse_bytes(b"123456789abcdef0123456789abcdef1", 16).unwrap();
        for p in [&CHAR3_97, &CHAR3_163] {
            let key = scalar_mul(p.generator(), &scalar, p).unwrap();
            let message = format!("ecdlp.live|v1|{}|34945012|char3_tester", p.id);
            let signature = p.sign_with_scalar(&scalar, message.as_bytes()).unwrap();
            assert_eq!(signature.len(), 2 * p.scalar_bytes);
            p.verify_signature(key, message.as_bytes(), &signature)
                .unwrap();
            assert_eq!(
                signature,
                p.sign_with_scalar(&scalar, message.as_bytes()).unwrap(),
                "{} deterministic signature",
                p.id
            );
        }
    }

    #[test]
    fn batched_affine_addition_matches_projective_edge_cases() {
        for p in [&CHAR3_97, &CHAR3_163] {
            let g = p.generator();
            let two = scalar_mul(g, &BigUint::from(2u8), p).unwrap();
            let three = scalar_mul(g, &BigUint::from(3u8), p).unwrap();
            let negative = Point {
                x: g.x,
                y: g.y.neg(p),
            };
            let pairs = [(g, g), (g, negative), (g, two), (two, three), (three, g)];
            let batch = batch_add(&pairs, p);
            for (i, &(left, right)) in pairs.iter().enumerate() {
                assert_eq!(batch[i], add_points(left, right, p), "{} pair {i}", p.id);
            }
        }
    }

    #[test]
    fn checkpointed_generic_rho_solves_characteristic_three_group() {
        let p = &TEST_F3;
        let target = scalar_mul(p.generator(), &BigUint::from(3u8), p).unwrap();
        let checkpoint = std::env::temp_dir().join(format!(
            "char3-rho-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for _ in 0..2 {
            let stats = crate::general::solve_char3(
                p,
                target,
                crate::general::Options {
                    threads: 2,
                    dp_bits: 1,
                    seed: 34945012,
                    seconds: 5,
                    max_points: 1000,
                    checkpoint: Some(&checkpoint),
                },
            )
            .unwrap();
            assert_eq!(stats.scalar, Some(BigUint::from(3u8)));
            assert!(stats.ops > 0);
            assert!(checkpoint.exists());
        }
        std::fs::remove_file(checkpoint).unwrap();
    }
}
