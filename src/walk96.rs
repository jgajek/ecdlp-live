//! Shared exact 96-bit walk representation and CPU reference for CUDA jobs.
use crate::{
    general::{Group, Point},
    Result,
};
use ecdlp_core::{
    big_weierstrass::{BigPoint, BigWeierstrassCurve},
    curves::CurveId,
    rho::SplitMix64,
};
use num_bigint::BigUint;
use num_traits::{One, Zero};
use serde::{Deserialize, Serialize};
pub const CURVES: [CurveId; 9] = [
    CurveId::Ecdlp36,
    CurveId::Ecdlp52,
    CurveId::Ecdlp64,
    CurveId::Ecdlp80,
    CurveId::Ecdlp96,
    CurveId::Ss36,
    CurveId::Ss52,
    CurveId::Ss68,
    CurveId::Bn96,
];
pub fn supported(id: CurveId) -> bool {
    CURVES.contains(&id)
}
pub fn precomputed_supported(id: CurveId) -> bool {
    matches!(
        id,
        CurveId::Ecdlp36
            | CurveId::Ss36
            | CurveId::Ecdlp52
            | CurveId::Ss52
            | CurveId::Ecdlp64
            | CurveId::Ecdlp80
            | CurveId::Ss68
    )
}
pub fn default_dp(id: CurveId) -> u32 {
    match id {
        CurveId::Ecdlp36 | CurveId::Ss36 => 4,
        CurveId::Ecdlp52 | CurveId::Ss52 => 10,
        CurveId::Ss68 => 14,
        CurveId::Ecdlp64 => 16,
        CurveId::Ecdlp80 => 22,
        _ => 30,
    }
}

#[repr(C)]
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub(crate) struct U(pub(crate) [u32; 3]);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Walk {
    pub(crate) x: U,
    pub(crate) y: U,
    pub(crate) a: U,
    pub(crate) b: U,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Params {
    pub(crate) p: U,
    pub(crate) n: U,
    pub(crate) one: U,
    pub(crate) curve_a: U,
    pub(crate) r2: U,
    pub(crate) n0: u32,
}

pub(crate) fn limbs(n: &BigUint) -> U {
    assert!(n.bits() <= 96);
    let v = n.to_u32_digits();
    U(std::array::from_fn(|i| v.get(i).copied().unwrap_or(0)))
}
pub(crate) fn integer(n: U) -> BigUint {
    BigUint::new(n.0.to_vec())
}

type FInt = crypto_bigint::Uint<{ 128 / crypto_bigint::Word::BITS as usize }>;
type F128 = crate::fixed::Field<{ 128 / crypto_bigint::Word::BITS as usize }>;
fn raw128(v: U) -> FInt {
    let mut bytes = [0; 16];
    for (i, word) in v.0.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    FInt::from_le_slice(&bytes)
}
/// Allocation-free validation of raw GPU endpoints in the coordinator.
/// Device coordinates use R=2^96; convert to the CPU field's R=2^128 once.
pub(crate) struct Validator {
    f: F128,
    n: FInt,
    scale: FInt,
    a: FInt,
    b: FInt,
}
impl Validator {
    pub(crate) fn new(reference: &Reference) -> Self {
        let f = F128::new(&reference.c.p);
        Self {
            n: raw128(reference.params.n),
            scale: f.encode(&(BigUint::one() << 32usize)),
            a: f.encode(&reference.c.a),
            b: f.encode(&reference.c.b),
            f,
        }
    }
    pub(crate) fn valid(&self, w: Walk) -> bool {
        if raw128(w.x) >= self.f.modulus
            || raw128(w.y) >= self.f.modulus
            || raw128(w.a) >= self.n
            || raw128(w.b) >= self.n
            || (w.x == U::default() && w.y == U::default())
        {
            return false;
        }
        let x = self.f.mul(raw128(w.x), self.scale);
        let y = self.f.mul(raw128(w.y), self.scale);
        self.f.square(y)
            == self.f.add(
                self.f
                    .add(self.f.mul(self.f.square(x), x), self.f.mul(self.a, x)),
                self.b,
            )
    }
}
#[derive(Clone)]
pub(crate) struct Reference {
    pub(crate) group: Group,
    pub(crate) c: BigWeierstrassCurve,
    r: BigUint,
    rinv: BigUint,
    pub(crate) params: Params,
}
/// The verified six-point BN-96 orbit used by an opt-in CUDA DP search.
/// Device coordinates are Montgomery encoded; coefficients remain ordinary.
#[cfg(feature = "cuda")]
pub(crate) struct CubicOrbit {
    beta: BigUint,
    lambda: BigUint,
    pub(crate) beta_mont: U,
    negation_only: bool,
}
#[cfg(feature = "cuda")]
impl CubicOrbit {
    pub(crate) fn fingerprint(x: U) -> u32 {
        let h =
            (x.0[0] ^ x.0[1].rotate_left(11) ^ x.0[2].rotate_left(23)).wrapping_mul(0x9e37_79b1);
        (h ^ (h >> 16)) & 0x00ff_ffff
    }
    pub(crate) fn tag(w: Walk, phase: u32) -> u32 {
        debug_assert!(phase < 6);
        (Self::fingerprint(w.x) << 8) | phase
    }
    fn less_numeric(a: U, b: U) -> bool {
        (a.0[2], a.0[1], a.0[0]) < (b.0[2], b.0[1], b.0[0])
    }
    pub(crate) fn new(reference: &Reference) -> Result<Self> {
        let model = crate::native_model::Model::new(CurveId::Bn96, &reference.group.generator())?;
        if model.p != reference.c.p || model.n != reference.c.n {
            return Err("BN-96 orbit model does not match CUDA reference".into());
        }
        let (beta, lambda) = model
            .cubic_automorphism()?
            .ok_or("BN-96 cubic automorphism unavailable")?;
        Ok(Self {
            beta_mont: reference.mont(&beta),
            beta,
            lambda,
            negation_only: false,
        })
    }
    /// The same phase representation also supports the two-point sign orbit.
    /// This is available on the 64/80/96-bit NUMS curves without a cubic map.
    pub(crate) fn new_negation(reference: &Reference) -> Self {
        Self {
            beta: BigUint::one(),
            lambda: BigUint::one(),
            beta_mont: reference.params.one,
            negation_only: true,
        }
    }
    pub(crate) fn negation_only(&self) -> bool {
        self.negation_only
    }
    pub(crate) fn phase_count(&self) -> u32 {
        if self.negation_only {
            2
        } else {
            6
        }
    }
    fn x_orbit(&self, reference: &Reference, x: U) -> [U; 3] {
        let x0 = reference.normal(x);
        let x1 = &x0 * &self.beta % &reference.c.p;
        let x2 = &x1 * &self.beta % &reference.c.p;
        [x, reference.mont(&x1), reference.mont(&x2)]
    }
    pub(crate) fn distinguished(&self, reference: &Reference, w: Walk, mask: u32) -> bool {
        self.canonical_position(reference, w).0.x.0[0] & mask == 0
    }
    /// The BN-96 cubic automorphism fixes y; negation only changes its sign.
    /// This predicate is identical on all six physical representatives while
    /// leaving the device's ordinary (noncanonicalized) walk untouched.
    pub(crate) fn endpoint_distinguished_y(reference: &Reference, w: Walk, mask: u32) -> bool {
        if w.x == U::default() && w.y == U::default() {
            return false;
        }
        let negative_y = reference.negative_y(w.y);
        let canonical_y = if Self::less_numeric(negative_y, w.y) {
            negative_y
        } else {
            w.y
        };
        canonical_y.0[0] & mask == 0
    }
    /// Transform the physical point only. `phase` records the automorphism
    /// applied to its original coefficient relation, without doing scalar
    /// multiplication in the GPU hot path.
    pub(crate) fn canonical_position(&self, reference: &Reference, mut w: Walk) -> (Walk, u32) {
        if w.x == U::default() && w.y == U::default() {
            return (w, 0);
        }
        if self.negation_only {
            let neg_y = reference.negative_y(w.y);
            if Self::less_numeric(neg_y, w.y) {
                w.y = neg_y;
                return (w, 1);
            }
            return (w, 0);
        }
        let xs = self.x_orbit(reference, w.x);
        let turn = (1..3).fold(0, |best, i| {
            if Self::less_numeric(xs[i], xs[best]) {
                i
            } else {
                best
            }
        });
        w.x = xs[turn];
        let neg_y = reference.negative_y(w.y);
        let mut phase = turn as u32;
        if Self::less_numeric(neg_y, w.y) {
            w.y = neg_y;
            phase += 3;
        }
        (w, phase)
    }
    pub(crate) fn compose_phase(base: u32, delta: u32) -> u32 {
        debug_assert!(base < 6 && delta < 6);
        ((base % 3 + delta % 3) % 3) + 3 * ((base / 3) ^ (delta / 3))
    }
    pub(crate) fn compose(&self, base: u32, delta: u32) -> u32 {
        if self.negation_only {
            debug_assert!(base < 2 && delta < 2);
            base ^ delta
        } else {
            Self::compose_phase(base, delta)
        }
    }
    fn factor(&self, reference: &Reference, phase: u32) -> BigUint {
        if self.negation_only {
            debug_assert!(phase < 2);
            return if phase == 0 {
                BigUint::one()
            } else {
                &reference.c.n - BigUint::one()
            };
        }
        let mut factor = self
            .lambda
            .modpow(&BigUint::from(phase % 3), &reference.c.n);
        if phase >= 3 {
            factor = (&reference.c.n - factor) % &reference.c.n;
        }
        factor
    }
    /// Convert a canonical physical endpoint back to ordinary coefficients.
    pub(crate) fn normalize(&self, reference: &Reference, mut w: Walk, phase: u32) -> Walk {
        let factor = self.factor(reference, phase);
        w.a = limbs(&(integer(w.a) * &factor % &reference.c.n));
        w.b = limbs(&(integer(w.b) * &factor % &reference.c.n));
        w
    }
    pub(crate) fn canonical(&self, reference: &Reference, w: Walk) -> Walk {
        let (physical, phase) = self.canonical_position(reference, w);
        self.normalize(reference, physical, phase)
    }
    /// Jump coordinates stay fixed; coefficient pairs are expressed in each
    /// phase's inverse basis so adding a physical jump keeps exact relations.
    pub(crate) fn phase_table(&self, reference: &Reference, table: &[Walk]) -> Result<Vec<Walk>> {
        let mut out = Vec::with_capacity(self.phase_count() as usize * table.len());
        for phase in 0..self.phase_count() {
            let inverse = self
                .factor(reference, phase)
                .modinv(&reference.c.n)
                .ok_or("CUDA orbit scalar is not invertible")?;
            for &base in table {
                let mut t = base;
                t.a = limbs(&(integer(t.a) * &inverse % &reference.c.n));
                t.b = limbs(&(integer(t.b) * &inverse % &reference.c.n));
                out.push(t);
            }
        }
        Ok(out)
    }
}
impl Reference {
    pub(crate) fn new(id: CurveId) -> Result<Self> {
        if !supported(id) {
            return Err("CUDA supports ecdlp-36/52/64/80/96, ss-36/52/68 and bn-96; select a CPU backend for this curve".into());
        }
        let group = Group::for_curve(id);
        let Group::Big(c) = &group else {
            unreachable!()
        };
        let c = (**c).clone();
        if c.p.bits() > 96 || c.n.bits() > 96 {
            return Err("CUDA coordinate or scalar modulus exceeds 96 bits".into());
        }
        let r = (BigUint::one() << 96usize) % &c.p;
        let rinv = r.modinv(&c.p).ok_or("invalid Montgomery radix")?;
        let p0 = limbs(&c.p).0[0];
        let mut inverse = 1u32;
        for _ in 0..5 {
            inverse = inverse.wrapping_mul(2u32.wrapping_sub(p0.wrapping_mul(inverse)));
        }
        let params = Params {
            p: limbs(&c.p),
            n: limbs(&c.n),
            one: limbs(&r),
            curve_a: limbs(&(&c.a * &r % &c.p)),
            r2: limbs(&(&r * &r % &c.p)),
            n0: inverse.wrapping_neg(),
        };
        Ok(Self {
            group,
            c,
            r,
            rinv,
            params,
        })
    }
    pub(crate) fn mont(&self, n: &BigUint) -> U {
        limbs(&(n * &self.r % &self.c.p))
    }
    pub(crate) fn normal(&self, n: U) -> BigUint {
        integer(n) * &self.rinv % &self.c.p
    }
    pub(crate) fn point(&self, w: Walk) -> Point {
        if w.x == U::default() && w.y == U::default() {
            Point::Big(BigPoint::Inf)
        } else {
            Point::Big(BigPoint::Affine(self.normal(w.x), self.normal(w.y)))
        }
    }
    pub(crate) fn encode(&self, q: Point, a: BigUint, b: BigUint) -> Walk {
        let (x, y) = match q {
            Point::Big(BigPoint::Affine(x, y)) => (self.mont(&x), self.mont(&y)),
            Point::Big(BigPoint::Inf) => (U::default(), U::default()),
            _ => unreachable!(),
        };
        Walk {
            x,
            y,
            a: limbs(&a),
            b: limbs(&b),
        }
    }
    pub(crate) fn expected(&self, w: Walk, target: &Point) -> Point {
        self.group.plus(
            &self.group.scale(&self.group.generator(), &integer(w.a)),
            &self.group.scale(target, &integer(w.b)),
        )
    }
    pub(crate) fn valid(&self, w: Walk) -> bool {
        integer(w.x) < self.c.p
            && integer(w.y) < self.c.p
            && integer(w.a) < self.c.n
            && integer(w.b) < self.c.n
            && match self.point(w) {
                Point::Big(BigPoint::Affine(x, y)) => {
                    (&y * &y) % &self.c.p
                        == ((&x * &x % &self.c.p) * &x + &self.c.a * &x + &self.c.b) % &self.c.p
                }
                _ => false,
            }
    }
    pub(crate) fn table(&self, target: &Point, seed: u64) -> Vec<Walk> {
        let mut rng = SplitMix64::new(seed);
        (0..64)
            .map(|_| loop {
                let a = random(&mut rng) % &self.c.n;
                let b = random(&mut rng) % &self.c.n;
                let q = self.group.plus(
                    &self.group.scale(&self.group.generator(), &a),
                    &self.group.scale(target, &b),
                );
                if matches!(q, Point::Big(BigPoint::Affine(_, _))) {
                    break self.encode(q, a, b);
                }
            })
            .collect()
    }
    pub(crate) fn states(&self, target: &Point, seed: u64, n: usize) -> Vec<Walk> {
        let mut rng = SplitMix64::new(seed);
        let mut a = random(&mut rng) % &self.c.n;
        let b = random(&mut rng) % &self.c.n;
        let mut q = self.group.plus(
            &self.group.scale(&self.group.generator(), &a),
            &self.group.scale(target, &b),
        );
        (0..n)
            .map(|_| {
                let w = self.encode(q.clone(), a.clone(), b.clone());
                a = (&a + BigUint::one()) % &self.c.n;
                q = self.group.plus(&q, &self.group.generator());
                w
            })
            .collect()
    }
    pub(crate) fn recover(&self, target: &Point, left: Walk, right: Walk) -> Option<BigUint> {
        let n = &self.c.n;
        let num = (integer(right.a) + n - integer(left.a)) % n;
        let den = (integer(left.b) + n - integer(right.b)) % n;
        let d = num * den.modinv(n)? % n;
        (!d.is_zero() && self.group.scale(&self.group.generator(), &d) == *target).then_some(d)
    }
    /// Negation in the device's Montgomery representation is still p-y.
    /// This runs only for emitted distinguished points, outside the GPU walk.
    pub(crate) fn negative_y(&self, y: U) -> U {
        if y == U::default() {
            return y;
        }
        let mut out = [0u32; 3];
        let mut borrow = 0u64;
        for (i, slot) in out.iter_mut().enumerate() {
            let top = u64::from(self.params.p.0[i]);
            let subtrahend = u64::from(y.0[i]) + borrow;
            *slot = top.wrapping_sub(subtrahend) as u32;
            borrow = u64::from(top < subtrahend);
        }
        debug_assert_eq!(borrow, 0);
        U(out)
    }
    /// If two walks reach P and -P, negate the second relation before solving.
    /// The final scalar is checked against the original target by recover().
    pub(crate) fn recover_opposite(
        &self,
        target: &Point,
        left: Walk,
        right: Walk,
    ) -> Option<BigUint> {
        if left.x != right.x || left.y == right.y || left.y != self.negative_y(right.y) {
            return None;
        }
        let n = &self.c.n;
        let mut negated = right;
        negated.y = left.y;
        negated.a = limbs(&((n - integer(right.a)) % n));
        negated.b = limbs(&((n - integer(right.b)) % n));
        self.recover(target, left, negated)
    }
}
pub(crate) fn random(rng: &mut SplitMix64) -> BigUint {
    (BigUint::from(rng.next_u64()) << 64) + rng.next_u64()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bn96_parameters_fit_the_kernel_and_match_independent_curve_vectors() {
        let r = Reference::new(CurveId::Bn96).unwrap();
        let number = |s: &[u8]| BigUint::parse_bytes(s, 16).unwrap();
        // Published BN-96 constants, also pinned by the independent Python
        // curve/signature auditor. This is not a pseudo-Mersenne field.
        assert_eq!(r.c.p, number(b"800edc33324abaad30caa07b"));
        assert_eq!(r.c.n, number(b"800edc33324a059dbcf2a185"));
        assert_eq!(r.c.a, BigUint::zero());
        assert_eq!(r.c.b, 3u32.into());
        assert_eq!(
            r.group.generator(),
            Point::Big(BigPoint::Affine(1u32.into(), 2u32.into()))
        );
        assert_eq!(r.c.p.bits(), 96);
        assert_eq!(r.c.n.bits(), 96);
        assert!(supported(CurveId::Bn96));
        assert!(!supported(CurveId::Bn128));
        assert!(Reference::new(CurveId::Bn128).is_err());
    }
    #[cfg(feature = "cuda")]
    #[test]
    fn bn96_cubic_orbit_is_invariant_and_recovers_original_scalar() {
        let r = Reference::new(CurveId::Bn96).unwrap();
        let orbit = CubicOrbit::new(&r).unwrap();
        let d = BigUint::from(987654321u64);
        let q = r.group.scale(&r.group.generator(), &d);
        let (a, b) = (BigUint::from(13u32), BigUint::from(17u32));
        let point = r.group.plus(
            &r.group.scale(&r.group.generator(), &a),
            &r.group.scale(&q, &b),
        );
        let base = r.encode(point, a.clone(), b.clone());
        let transform = |mut w: Walk, turns: u32, negative: bool| {
            let x = r.normal(w.x) * orbit.beta.modpow(&BigUint::from(turns), &r.c.p) % &r.c.p;
            w.x = r.mont(&x);
            let factor = orbit.lambda.modpow(&BigUint::from(turns), &r.c.n);
            w.a = limbs(&(integer(w.a) * &factor % &r.c.n));
            w.b = limbs(&(integer(w.b) * factor % &r.c.n));
            if negative {
                w.y = r.negative_y(w.y);
                w.a = limbs(&((&r.c.n - integer(w.a)) % &r.c.n));
                w.b = limbs(&((&r.c.n - integer(w.b)) % &r.c.n));
            }
            w
        };
        let canonical = orbit.canonical(&r, base);
        assert_eq!(r.expected(canonical, &q), r.point(canonical));
        let table = r.table(&q, 42);
        let phase_table = orbit.phase_table(&r, &table).unwrap();
        let mut converged_paths = Vec::new();
        for turns in 0..3 {
            for negative in [false, true] {
                let w = transform(base, turns, negative);
                assert!(r.valid(w));
                assert_eq!(r.expected(w, &q), r.point(w));
                assert_eq!(orbit.canonical(&r, w), canonical);
                let (mut physical, mut phase) = orbit.canonical_position(&r, w);
                assert_eq!(orbit.normalize(&r, physical, phase), canonical);
                for mask in [1, 3, 7, 15, 31] {
                    assert_eq!(
                        orbit.distinguished(&r, w, mask),
                        orbit.distinguished(&r, base, mask)
                    );
                    assert_eq!(
                        CubicOrbit::endpoint_distinguished_y(&r, w, mask),
                        CubicOrbit::endpoint_distinguished_y(&r, base, mask)
                    );
                    assert_eq!(
                        CubicOrbit::endpoint_distinguished_y(&r, w, mask),
                        canonical.y.0[0] & mask == 0
                    );
                }
                for _ in 0..10 {
                    let old = physical;
                    let old_phase = phase;
                    let t = phase_table[phase as usize * 64 + crate::cuda::selector(physical)];
                    let next = r.encode(
                        r.group.plus(&r.point(physical), &r.point(t)),
                        (integer(physical.a) + integer(t.a)) % &r.c.n,
                        (integer(physical.b) + integer(t.b)) % &r.c.n,
                    );
                    let (mut canonical_next, delta) = orbit.canonical_position(&r, next);
                    phase = CubicOrbit::compose_phase(phase, delta);
                    if (canonical_next.x != U::default() || canonical_next.y != U::default())
                        && crate::cuda::selector(canonical_next) == crate::cuda::selector(old)
                    {
                        let doubled = r.encode(
                            r.group.plus(&r.point(old), &r.point(old)),
                            (integer(old.a) * 2u32) % &r.c.n,
                            (integer(old.b) * 2u32) % &r.c.n,
                        );
                        let (corrected, delta) = orbit.canonical_position(&r, doubled);
                        canonical_next = corrected;
                        phase = CubicOrbit::compose_phase(old_phase, delta);
                    }
                    physical = canonical_next;
                    let normalized = orbit.normalize(&r, physical, phase);
                    assert_eq!(r.expected(normalized, &q), r.point(normalized));
                }
                converged_paths.push(physical);
            }
        }
        assert!(converged_paths
            .iter()
            .all(|&p| p.x == converged_paths[0].x && p.y == converged_paths[0].y));
        let b2 = BigUint::from(29u32);
        let a2 = (&a + &b * &d + &r.c.n - (&b2 * &d % &r.c.n)) % &r.c.n;
        let other_point = r.group.plus(
            &r.group.scale(&r.group.generator(), &a2),
            &r.group.scale(&q, &b2),
        );
        let other = transform(r.encode(other_point, a2, b2), 2, true);
        assert_eq!(
            r.recover(&q, canonical, orbit.canonical(&r, other)),
            Some(d)
        );
    }
    #[cfg(feature = "cuda")]
    #[test]
    fn nums_negation_orbit_preserves_original_relations_and_jump_phases() {
        for id in [CurveId::Ecdlp64, CurveId::Ecdlp80, CurveId::Ecdlp96] {
            let r = Reference::new(id).unwrap();
            let orbit = CubicOrbit::new_negation(&r);
            assert!(orbit.negation_only());
            assert_eq!(orbit.phase_count(), 2);
            let secret = BigUint::from(987654321u64);
            let target = r.group.scale(&r.group.generator(), &secret);
            let a = BigUint::from(13u32);
            let b = BigUint::from(17u32);
            let point = r.group.plus(
                &r.group.scale(&r.group.generator(), &a),
                &r.group.scale(&target, &b),
            );
            let base = r.encode(point, a, b);
            let mut opposite = base;
            opposite.y = r.negative_y(base.y);
            opposite.a = limbs(&((&r.c.n - integer(base.a)) % &r.c.n));
            opposite.b = limbs(&((&r.c.n - integer(base.b)) % &r.c.n));
            let canonical = orbit.canonical(&r, base);
            assert_eq!(canonical, orbit.canonical(&r, opposite));
            assert_eq!(r.expected(canonical, &target), r.point(canonical));
            let other_a = (&r.c.n + integer(base.a) - &secret) % &r.c.n;
            let other_b = integer(base.b) + BigUint::one();
            let second = r.encode(r.point(base), other_a.clone(), other_b.clone());
            assert_eq!(
                r.recover(&target, canonical, orbit.canonical(&r, second)),
                Some(secret.clone())
            );
            let negated_second = r.encode(
                r.point(opposite),
                (&r.c.n - other_a) % &r.c.n,
                (&r.c.n - other_b) % &r.c.n,
            );
            assert_eq!(
                r.recover(&target, canonical, orbit.canonical(&r, negated_second)),
                Some(secret.clone())
            );
            let table = orbit.phase_table(&r, &r.table(&target, 42)).unwrap();
            assert_eq!(table.len(), 128);
            for start in [base, opposite] {
                let (mut physical, mut phase) = orbit.canonical_position(&r, start);
                for _ in 0..64 {
                    let jump = table[phase as usize * 64 + crate::cuda::selector(physical)];
                    let next = r.encode(
                        r.group.plus(&r.point(physical), &r.point(jump)),
                        (integer(physical.a) + integer(jump.a)) % &r.c.n,
                        (integer(physical.b) + integer(jump.b)) % &r.c.n,
                    );
                    let (canonical_next, delta) = orbit.canonical_position(&r, next);
                    physical = canonical_next;
                    phase = orbit.compose(phase, delta);
                    assert!(phase < 2);
                    let normalized = orbit.normalize(&r, physical, phase);
                    assert_eq!(r.expected(normalized, &target), r.point(normalized));
                }
            }
        }
    }
    #[test]
    fn fixed_coordinator_validation_matches_independent_big_integer_arithmetic() {
        for id in CURVES {
            let r = Reference::new(id).unwrap();
            let validator = Validator::new(&r);
            let target = r
                .group
                .scale(&r.group.generator(), &BigUint::from(1234567u32));
            for seed in 0..4 {
                for w in r.table(&target, seed) {
                    assert!(validator.valid(w));
                    for variant in 0..6 {
                        let mut bad = w;
                        match variant {
                            0 => bad.x = r.params.p,
                            1 => bad.y = r.params.p,
                            2 => bad.a = r.params.n,
                            3 => bad.b = r.params.n,
                            4 => bad.y.0[0] ^= 1,
                            _ => {
                                bad.x = U::default();
                                bad.y = U::default();
                            }
                        }
                        assert_eq!(
                            validator.valid(bad),
                            r.valid(bad),
                            "{} variant {variant}",
                            id.as_str()
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn opposite_point_collision_recovers_the_original_scalar_on_all_cuda_curves() {
        for id in CURVES {
            let r = Reference::new(id).unwrap();
            let secret = BigUint::from(1234567u32);
            let q = r.group.scale(&r.group.generator(), &secret);
            let opposite = r.group.scale(&q, &(&r.c.n - BigUint::one()));
            let left = r.encode(q.clone(), secret.clone(), BigUint::zero());
            let right = r.encode(opposite, BigUint::zero(), &r.c.n - BigUint::one());
            assert!(r.valid(left) && r.valid(right), "{}", id.as_str());
            assert_eq!(left.x, right.x, "{}", id.as_str());
            assert_eq!(r.negative_y(right.y), left.y, "{}", id.as_str());
            assert_eq!(r.negative_y(left.y), right.y, "{}", id.as_str());
            assert_eq!(r.negative_y(U::default()), U::default());
            assert_eq!(r.recover_opposite(&q, left, right), Some(secret));
            assert_eq!(r.recover_opposite(&q, left, left), None);
            let wrong = r.group.plus(&q, &r.group.generator());
            assert_eq!(r.recover_opposite(&wrong, left, right), None);
        }
    }
}
