//! Complete extended Edwards addition, a=1, d=-39081 (HWCD 2008).
//! Keep scalar multiplication projective and use one inversion at its boundary.
use num_bigint::BigUint;
use num_traits::{One, Zero};
type Affine = (BigUint, BigUint);
type Extended = (BigUint, BigUint, BigUint, BigUint);
fn encode(q: &Affine, p: &BigUint) -> Extended {
    (q.0.clone(), q.1.clone(), BigUint::one(), &q.0 * &q.1 % p)
}
fn add(q: &Extended, r: &Extended, p: &BigUint) -> Extended {
    let a = &q.0 * &r.0 % p;
    let b = &q.1 * &r.1 % p;
    let c = (p - 39081u32) * &q.3 * &r.3 % p;
    let d = &q.2 * &r.2 % p;
    let e = ((&q.0 + &q.1) * (&r.0 + &r.1) + p * 2u32 - &a - &b) % p;
    let f = (&d + p - c) % p;
    let g = (&d * 2u32 + p - &f) % p;
    let h = (&b + p - a) % p;
    (&e * &f % p, &g * &h % p, &f * &g % p, &e * &h % p)
}
fn decode(q: Extended, p: &BigUint) -> Affine {
    let inv = q.2.modinv(p).expect("complete Edwards Z is nonzero");
    (q.0 * &inv % p, q.1 * inv % p)
}
pub(super) fn plus(q: &Affine, r: &Affine) -> Affine {
    let p = ecdlp_core::ed448::field_p();
    decode(add(&encode(q, &p), &encode(r, &p), &p), &p)
}
pub(super) fn scale(q: &Affine, scalar: &BigUint) -> Affine {
    let p = ecdlp_core::ed448::field_p();
    let mut acc = (
        BigUint::zero(),
        BigUint::one(),
        BigUint::one(),
        BigUint::zero(),
    );
    let q = encode(q, &p);
    for bit in (0..scalar.bits()).rev() {
        acc = add(&acc, &acc, &p);
        if scalar.bit(bit) {
            acc = add(&acc, &q, &p);
        }
    }
    decode(acc, &p)
}
