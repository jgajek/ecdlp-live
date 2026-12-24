//! BN-160 protocol support for the site's December 23, 2026 addition.
//!
//! The pinned Rust core has generic prime-field arithmetic and RFC 9380
//! SVDW, but no BN-160 catalog ID. Keep the site's parameters and domain tag
//! here and pass them explicitly to those arithmetic routines.

use crate::Result;
use ecdlp_core::{
    big_weierstrass::{BigPoint, BigWeierstrassCurve, H2cMapKind},
    curves::CurveId,
    h2c::{hash_to_curve_big_svdw, rfc9380_message},
};
use num_bigint::BigUint;
use num_traits::{One, Zero};

pub const ID: &str = "bn-160";
const DST: &[u8] = b"ECDLP.LIVE-V1-with-BN160G1_XMD:SHA-256_SVDW_RO_";

fn hexnum(s: &str) -> BigUint {
    BigUint::parse_bytes(s.as_bytes(), 16).expect("static BN-160 parameter")
}

pub fn curve() -> BigWeierstrassCurve {
    BigWeierstrassCurve {
        // The pinned core's ID is used by its signer only to select SHA-256
        // versus SHA-512. BN-128 also selects SHA-256. All public protocol
        // identity and RFC 9380 inputs are supplied explicitly below.
        id: CurveId::Bn128,
        coord_bytes: 20,
        scalar_bytes: 20,
        h2c_map: H2cMapKind::Svdw,
        z_signed: 1,
        h2c_l_bytes: 36,
        p: hexnum("ffffffda48afd02cccf4fe550dc1ddf3f4046e43"),
        a: BigUint::zero(),
        b: BigUint::from(3u8),
        n: hexnum("ffffffda48afd02cccf3fe550dd4bad595810cdd"),
        h: BigUint::one(),
        gx: BigUint::one(),
        gy: BigUint::from(2u8),
    }
}

pub fn target(round: u64, randomness: &[u8; 32]) -> Result<BigPoint> {
    let c = curve();
    let message = rfc9380_message(round, randomness);
    let (x, y) = hash_to_curve_big_svdw(&c, &message, DST)?;
    if !c.is_on_curve(&x, &y)
        || c.scalar_mul_raw(&BigPoint::Affine(x.clone(), y.clone()), &c.n) != BigPoint::Inf
    {
        return Err("BN-160 target is outside the declared prime-order group".into());
    }
    Ok(BigPoint::Affine(x, y))
}

pub fn compressed(point: &BigPoint) -> Result<Vec<u8>> {
    let c = curve();
    let BigPoint::Affine(x, y) = point else {
        return Err("BN-160 identity cannot be a public key".into());
    };
    if !c.is_on_curve(x, y) || c.scalar_mul_raw(point, &c.n) != BigPoint::Inf {
        return Err("invalid BN-160 public key".into());
    }
    let mut encoded = vec![if y.bit(0) { 3 } else { 2 }];
    encoded.extend(c.encode_coord(x));
    Ok(encoded)
}

pub fn sign(scalar: &BigUint, message: &[u8]) -> Result<Vec<u8>> {
    let c = curve();
    let (r, s) = c.sign(scalar, message)?;
    let mut signature = c.encode_scalar(&r);
    signature.extend(c.encode_scalar(&s));
    Ok(signature)
}

pub fn verify(point: &BigPoint, message: &[u8], signature: &[u8]) -> Result<()> {
    let c = curve();
    let BigPoint::Affine(x, y) = point else {
        return Err("BN-160 identity cannot be a public key".into());
    };
    if signature.len() != 40 {
        return Err("invalid BN-160 P1363 signature length".into());
    }
    if !c.is_on_curve(x, y) || c.scalar_mul_raw(point, &c.n) != BigPoint::Inf {
        return Err("invalid BN-160 public key".into());
    }
    let r = BigUint::from_bytes_be(&signature[..20]);
    let s = BigUint::from_bytes_be(&signature[20..]);
    if !c.verify(x, y, message, &r, &s) {
        return Err("invalid or noncanonical BN-160 signature".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_and_two_published_daily_targets() {
        let c = curve();
        assert_eq!(c.p.bits(), 160);
        assert_eq!(c.n.bits(), 160);
        assert!(c.is_on_curve(&c.gx, &c.gy));
        assert_eq!(c.scalar_mul_raw(&c.generator(), &c.n), BigPoint::Inf);
        for (round, randomness, expected) in [
            (
                35060212,
                "a04e1d54af3104a07b64c4b10e3d8a940177a62fd70fc914628a9350f4ef749b",
                "0209daff1782b395b432926c25a0395bde959b1c0b",
            ),
            (
                35089012,
                "a726f396c1d8a0a195adb2d3df7dd55dcf14f240309388219de155ca75627f56",
                "0256672797c5dfabc4a461916f9ee10217692f5049",
            ),
        ] {
            let randomness: [u8; 32] = hex::decode(randomness).unwrap().try_into().unwrap();
            assert_eq!(
                hex::encode(compressed(&target(round, &randomness).unwrap()).unwrap()),
                expected
            );
        }
    }

    #[test]
    fn signatures_are_low_s_and_message_bound() {
        let c = curve();
        let scalar = BigUint::from(123456789u64);
        let point = c.scalar_mul_raw(&c.generator(), &scalar);
        let message = b"ecdlp.live|v1|bn-160|35089012|example";
        let signature = sign(&scalar, message).unwrap();
        verify(&point, message, &signature).unwrap();
        assert!(verify(&point, b"different", &signature).is_err());
        let mut high_s = signature.clone();
        let s = BigUint::from_bytes_be(&signature[20..]);
        high_s[20..].copy_from_slice(&c.encode_scalar(&(&c.n - s)));
        assert!(verify(&point, message, &high_s).is_err());
    }

    #[test]
    fn generic_route_uses_the_bn160_generator() {
        let stats = crate::general::solve_bn160(
            curve().generator(),
            crate::general::Options {
                threads: 1,
                dp_bits: 4,
                seed: 1,
                seconds: 1,
                max_points: 16,
                checkpoint: None,
            },
        )
        .unwrap();
        assert_eq!(stats.scalar, Some(BigUint::one()));
    }
}
