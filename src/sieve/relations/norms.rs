//! Fixed-width norms for the verified Phi8/quadratic family.
//! Narrow and three-limb modes preserve the established small-field paths;
//! five limbs cover coefficients through 256 bits at physical coordinates <=10^6.
use super::*;
use std::cmp::Ordering as Cmp;
mod huge;
pub(super) use huge::Huge;

// Every accepted grid proves |a|,b<=10^6. The sum of the absolute
// quadratic terms is at most (|u|+2v)*10^12, including intermediate sums.
const MAX_NARROW_WEIGHT: u128 = i128::MAX as u128 / 1_000_000_000_000;

#[derive(Clone, Copy)]
pub(super) struct Small {
    pub u: i128,
    pub v: i128,
    pub c: i128,
    pub discriminant: Option<u128>,
}
#[derive(Clone)]
pub(super) struct Model {
    pub u: BigUint,
    pub negative_u: bool,
    pub v: BigUint,
    pub c: i128,
    pub discriminant: BigUint,
    pub small: Option<Small>,
}
impl Model {
    fn residue(value: &BigUint, modulus: u64) -> u64 {
        if let Some(word) = value.to_u128() {
            return (word % u128::from(modulus)) as u64;
        }
        let mut remainder = 0u128;
        for limb in value.iter_u64_digits().rev() {
            remainder = ((remainder << 64) | u128::from(limb)) % u128::from(modulus);
        }
        remainder as u64
    }
    pub fn u_mod(&self, modulus: u64) -> u64 {
        Self::residue(&self.u, modulus)
    }
    pub fn v_mod(&self, modulus: u64) -> u64 {
        Self::residue(&self.v, modulus)
    }
    pub fn new(g: &[BigInt]) -> Result<Self> {
        let u = g[1].magnitude().clone();
        let v = g[2]
            .to_biguint()
            .filter(|v| !v.is_zero())
            .ok_or("invalid quadratic leading coefficient")?;
        // Physical coefficients are bounded by one million. Each quadratic
        // norm is the sum of at most two 256-bit coefficients times a
        // 40-bit product, so five limbs leave more than 20 bits of headroom.
        if u.bits() > 256 || v.bits() > 256 {
            return Err("quadratic coefficient exceeds the five-limb norm bound".into());
        }
        let c = if g[0] == g[2] {
            1
        } else if g[0] == -&g[2] {
            -1
        } else {
            return Err("unsupported quadratic constant".into());
        };
        let discriminant = (&g[1] * &g[1] - BigInt::from(4) * &g[0] * &g[2])
            .magnitude()
            .clone();
        let big_gcd = |mut a: BigUint, mut b: BigUint| {
            while !b.is_zero() {
                let r = &a % &b;
                a = b;
                b = r;
            }
            a
        };
        if big_gcd(u.clone(), v.clone()) != BigUint::one()
            || big_gcd(v.clone(), &discriminant % &v) != BigUint::one()
        {
            return Err("unproved quadratic denominator ideal".into());
        }
        let small = v
            .to_u128()
            .zip(u.to_u128())
            .and_then(|(v, u)| {
                v.checked_mul(2)
                    .and_then(|twice| twice.checked_add(u))
                    .filter(|&weight| weight <= MAX_NARROW_WEIGHT)
                    .map(|_| (u, v))
            })
            .map(|(_, v)| Small {
                u: g[1].to_i128().unwrap(),
                v: i128::try_from(v).unwrap(),
                c,
                discriminant: discriminant.to_u128(),
            });
        Ok(Self {
            u,
            negative_u: g[1].sign() == num_bigint::Sign::Minus,
            v,
            c,
            discriminant,
            small,
        })
    }
    pub fn strings(&self, a: i32, b: u32) -> [String; 2] {
        let (a, b) = (BigInt::from(a), BigInt::from(b));
        let u = BigInt::from_biguint(
            if self.negative_u {
                num_bigint::Sign::Minus
            } else {
                num_bigint::Sign::Plus
            },
            self.u.clone(),
        );
        [
            (a.pow(4) + b.pow(4)).to_string(),
            (BigInt::from(self.v.clone()) * (&a * &a + BigInt::from(self.c) * &b * &b) - u * a * b)
                .to_string(),
        ]
    }
    pub fn bits(&self) -> u64 {
        if self.small.is_some() {
            128
        } else if self.u.bits() <= 128 && self.v.bits() <= 128 {
            192
        } else {
            320
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Wide([u64; 3]);
impl Ord for Wide {
    fn cmp(&self, other: &Self) -> Cmp {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }
}
impl PartialOrd for Wide {
    fn partial_cmp(&self, other: &Self) -> Option<Cmp> {
        Some(self.cmp(other))
    }
}
impl Wide {
    pub fn from_big(n: &BigUint) -> Option<Self> {
        if n.bits() > 192 {
            return None;
        }
        let mut words = [0u64; 3];
        for (i, word) in n.iter_u64_digits().enumerate() {
            words[i] = word;
        }
        Some(Self(words))
    }

    fn mul_word(x: u128, y: u64) -> Self {
        let low = u128::from(x as u64) * u128::from(y);
        let high = (x >> 64) * u128::from(y) + (low >> 64);
        Self([low as u64, high as u64, (high >> 64) as u64])
    }
    fn add(self, other: Self) -> Self {
        let mut result = [0; 3];
        let mut carry = 0u128;
        for (i, limb) in result.iter_mut().enumerate() {
            let t = u128::from(self.0[i]) + u128::from(other.0[i]) + carry;
            *limb = t as u64;
            carry = t >> 64;
        }
        assert_eq!(carry, 0, "proved norm bound exceeded");
        Self(result)
    }
    fn sub(self, other: Self) -> Self {
        assert!(self >= other);
        let mut result = [0; 3];
        let mut borrow = false;
        for (i, limb) in result.iter_mut().enumerate() {
            let (x, b) = self.0[i].overflowing_sub(other.0[i]);
            let (x, c) = x.overflowing_sub(u64::from(borrow));
            *limb = x;
            borrow = b || c;
        }
        assert!(!borrow);
        Self(result)
    }
    fn div_rem(self, p: u64) -> (Self, u64) {
        let mut out = [0; 3];
        let mut rem = 0u128;
        for i in (0..3).rev() {
            let t = (rem << 64) | u128::from(self.0[i]);
            out[i] = (t / u128::from(p)) as u64;
            rem = t % u128::from(p);
        }
        (Self(out), rem as u64)
    }
}
pub(super) trait Norm: Copy + Ord {
    type Form: Copy;
    fn prepare(model: &Model) -> Self::Form;
    fn forms(form: &Self::Form, a: i32, b: u32) -> [Self; 2];
    fn from_u128(n: u128) -> Self;
    fn to_u128(self) -> Option<u128>;
    fn big(self) -> BigUint;
    fn remove_two(self, odd: bool) -> Self;
    fn divide(self, p: u64) -> (Self, u64);
    fn strip(&mut self, p: u64) -> u32 {
        if *self == Self::from_u128(0) {
            return 0;
        }
        let mut exponent = 0;
        loop {
            let (q, r) = self.divide(p);
            if r != 0 {
                break;
            }
            *self = q;
            exponent += 1;
        }
        exponent
    }
    fn strip_cached(&mut self, p: u64, inverse: u64) -> u32;
    fn secondary(self, tree: &secondary::ProductTree) -> (Self, Vec<(u32, u32)>);
}
impl Norm for u128 {
    type Form = Small;
    fn prepare(model: &Model) -> Small {
        model.small.expect("selected narrow norm model")
    }
    fn forms(f: &Small, a: i32, b: u32) -> [Self; 2] {
        let (a, b) = (i128::from(a), i128::from(b));
        [
            (a.pow(4) + b.pow(4)) as u128,
            (f.v * a * a - f.u * a * b + f.c * f.v * b * b).unsigned_abs(),
        ]
    }
    fn from_u128(n: u128) -> Self {
        n
    }
    fn to_u128(self) -> Option<u128> {
        Some(self)
    }
    fn big(self) -> BigUint {
        self.into()
    }
    fn remove_two(self, odd: bool) -> Self {
        self >> u32::from(odd)
    }
    fn divide(self, p: u64) -> (Self, u64) {
        (self / u128::from(p), (self % u128::from(p)) as u64)
    }
    fn strip(&mut self, p: u64) -> u32 {
        if *self == 0 || !self.is_multiple_of(u128::from(p)) {
            return 0;
        }
        let mut exponent = 0;
        while self.is_multiple_of(u128::from(p)) {
            *self /= u128::from(p);
            exponent += 1;
        }
        exponent
    }
    fn secondary(self, tree: &secondary::ProductTree) -> (Self, Vec<(u32, u32)>) {
        tree.strip(self)
    }
    fn strip_cached(&mut self, p: u64, inverse: u64) -> u32 {
        if p & 1 == 0 {
            return self.strip(p);
        }
        if *self == 0 {
            return 0;
        }
        let mut exponent = 0;
        while let Some(q) = reciprocal::quotient128(*self, p, inverse) {
            *self = q;
            exponent += 1;
        }
        exponent
    }
}
impl Norm for Wide {
    type Form = (u128, bool, u128, i128);
    fn prepare(m: &Model) -> Self::Form {
        (
            m.u.to_u128().expect("selected three-limb norm model"),
            m.negative_u,
            m.v.to_u128().expect("selected three-limb norm model"),
            m.c,
        )
    }
    fn forms(f: &Self::Form, a: i32, b: u32) -> [Self; 2] {
        let (u, negative_u, v, c) = *f;
        let (a, b) = (i64::from(a), i64::from(b));
        let x = i128::from(a * a) + c * i128::from(b * b);
        let y = a * b;
        let left = Self::mul_word(v, x.unsigned_abs() as u64);
        let right = Self::mul_word(u, y.unsigned_abs());
        let same = (x < 0) == ((y >= 0) ^ negative_u);
        let quadratic = if same {
            left.add(right)
        } else if left >= right {
            left.sub(right)
        } else {
            right.sub(left)
        };
        [
            Self::from_u128(i128::from(a).pow(4) as u128 + i128::from(b).pow(4) as u128),
            quadratic,
        ]
    }
    fn from_u128(n: u128) -> Self {
        Self([n as u64, (n >> 64) as u64, 0])
    }
    fn to_u128(self) -> Option<u128> {
        (self.0[2] == 0).then_some(u128::from(self.0[0]) | (u128::from(self.0[1]) << 64))
    }
    fn big(self) -> BigUint {
        BigUint::new(
            self.0
                .into_iter()
                .flat_map(|n| [n as u32, (n >> 32) as u32])
                .collect(),
        )
    }
    fn remove_two(self, odd: bool) -> Self {
        if !odd {
            return self;
        }
        Self([
            (self.0[0] >> 1) | (self.0[1] << 63),
            (self.0[1] >> 1) | (self.0[2] << 63),
            self.0[2] >> 1,
        ])
    }
    fn divide(self, p: u64) -> (Self, u64) {
        self.div_rem(p)
    }
    fn strip_cached(&mut self, p: u64, inverse: u64) -> u32 {
        if p & 1 == 0 {
            return self.strip(p);
        }
        if *self == Self::from_u128(0) {
            return 0;
        }
        let mut exponent = 0;
        loop {
            if let Some(mut small) = self.to_u128() {
                exponent += small.strip_cached(p, inverse);
                *self = Self::from_u128(small);
                break;
            }
            match reciprocal::quotient(self.0, p, inverse) {
                Some(q) => {
                    self.0 = q;
                    exponent += 1;
                }
                None => break,
            }
        }
        exponent
    }
    fn secondary(mut self, tree: &secondary::ProductTree) -> (Self, Vec<(u32, u32)>) {
        if let Some(n) = self.to_u128() {
            let (r, f) = tree.strip(n);
            return (Self::from_u128(r), f);
        }
        let mut factors = Vec::new();
        for p in tree.wide_divisors(&self.big()) {
            let e = self.strip(u64::from(p));
            if e != 0 {
                factors.push((p, e));
            }
        }
        (self, factors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reciprocal_stripping_preserves_zero_nondivisors_powers_and_limb_transitions() {
        let mut seed = 42;
        for p in [2, 3, 5, 17, 65537, 1000000000000, u64::MAX] {
            let inverse = reciprocal::inverse(p);
            for _ in 0..1000 {
                let words = [random(&mut seed), random(&mut seed), random(&mut seed)];
                let mut original = Wide(words);
                let mut fast = original;
                assert_eq!(original.strip(p), fast.strip_cached(p, inverse));
                assert_eq!(original, fast);
                let mut small = u128::from(words[0]) | (u128::from(words[1]) << 64);
                let mut cached = small;
                assert_eq!(small.strip(p), cached.strip_cached(p, inverse));
                assert_eq!(small, cached);
            }
            let mut n = BigUint::one();
            while n.bits() <= 192 {
                let mut value = Wide::from_big(&n).unwrap();
                let mut cached = value;
                assert_eq!(value.strip(p), cached.strip_cached(p, inverse));
                assert_eq!(value, cached);
                n *= p;
            }
            let mut zero = Wide::default();
            assert_eq!(zero.strip_cached(p, inverse), 0);
            assert_eq!(zero, Wide::default());
        }
    }
    fn random(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *seed
    }
    #[test]
    fn three_limb_products_division_and_order_match_big_integers() {
        let mut seed = 42;
        for _ in 0..2000 {
            let x = u128::from(random(&mut seed)) | (u128::from(random(&mut seed)) << 64);
            let y = random(&mut seed);
            assert_eq!(Wide::mul_word(x, y).big(), BigUint::from(x) * y);
            let n = Wide([random(&mut seed), random(&mut seed), random(&mut seed)]);
            assert_eq!(Wide::from_big(&n.big()), Some(n));
            for p in [2, 3, 65537, 1_000_000_000_000, u64::MAX] {
                let (q, r) = n.div_rem(p);
                assert_eq!(q.big(), &n.big() / p);
                assert_eq!(BigUint::from(r), &n.big() % p);
            }
            let m = Wide([random(&mut seed), random(&mut seed), random(&mut seed)]);
            assert_eq!(n.cmp(&m), n.big().cmp(&m.big()));
            let (larger, smaller) = if n >= m { (n, m) } else { (m, n) };
            assert_eq!(larger.sub(smaller).big(), larger.big() - smaller.big());
            assert_eq!(n.remove_two(true).big(), n.big() >> 1);
        }
        assert!(Wide::from_big(&(BigUint::one() << 192)).is_none());
        assert_eq!(
            Wide::mul_word(u128::MAX, u64::MAX).big(),
            BigUint::from(u128::MAX) * u64::MAX
        );
        assert_eq!(std::mem::size_of::<Wide>(), 24);
    }
    #[test]
    fn narrow_signed_norm_bound_matches_exact_resultants_at_the_transition() {
        for u in [
            MAX_NARROW_WEIGHT - 2,
            MAX_NARROW_WEIGHT - 1,
            MAX_NARROW_WEIGHT,
            u128::MAX,
        ] {
            for negative in [false, true] {
                for c in [-1i32, 1] {
                    let magnitude = BigInt::from(u);
                    let g = vec![
                        BigInt::from(c),
                        if negative { -magnitude } else { magnitude },
                        BigInt::one(),
                    ];
                    let model = Model::new(&g).unwrap();
                    assert_eq!(model.small.is_some(), u == MAX_NARROW_WEIGHT - 2);
                    if let Some(small) = model.small {
                        assert!(small.discriminant.is_none());
                    }
                    for a in [-1_000_000, -999_999, -1, 0, 1, 999_999, 1_000_000] {
                        for b in [0, 1, 999_999, 1_000_000] {
                            let reference =
                                polynomial::resultant(&g, &[a.into(), b.into()]).unwrap();
                            let wide = Wide::forms(&Wide::prepare(&model), a, b)[1];
                            assert_eq!(wide.big(), *reference.magnitude());
                            if model.small.is_some() {
                                assert_eq!(
                                    BigUint::from(u128::forms(&u128::prepare(&model), a, b)[1]),
                                    *reference.magnitude()
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn selected_field_uses_proved_narrow_norms_without_narrowing_its_discriminant() {
        let polynomial: polynomial::Certificate = serde_json::from_str(include_str!(
            "../../../fixtures/sieve-fp2-ss128-selected.json"
        ))
        .unwrap();
        let mut job = super::super::tests::job("ss-128", 257);
        job.factor_base = Arc::new(FactorBase::construct(polynomial, 257).unwrap());
        job.quadratic_denominator =
            denominator(&job.factor_base.polynomial().polynomials().unwrap()[1]);
        let ctx = Context::new(&job).unwrap();
        assert_eq!(ctx.model.bits(), 128);
        assert!(ctx.model.small.unwrap().discriminant.is_none());
        for p in crate::sieve::factor_base::primes(97).unwrap() {
            let expected = (&ctx.model.v % p) != BigUint::zero()
                && (&ctx.model.discriminant % p) != BigUint::zero();
            assert_eq!(ctx.ordinary_norm(u128::from(p)), expected);
            assert_eq!(ctx.ordinary_norm(Wide::from_u128(p.into())), expected);
        }
        assert!(!ctx.ordinary_norm(Wide::from_big(&ctx.model.discriminant).unwrap()));
        assert!(!ctx.ordinary_norm(ctx.model.v.to_u128().unwrap()));
        assert!(ctx.ordinary_norm(1u128));
    }
    #[test]
    fn wide_signed_forms_match_independent_resultants_for_all_fields_and_extremes() {
        for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
            let poly = polynomial::Certificate::for_curve(curve).unwrap();
            let fields = poly.polynomials().unwrap();
            let model = Model::new(&fields[1]).unwrap();
            for a in [-1_000_000, -999_999, -32, -1, 0, 1, 32, 999_999, 1_000_000] {
                for b in [0, 1, 2, 31, 999_999, 1_000_000] {
                    let norms = Wide::forms(&Wide::prepare(&model), a, b);
                    for (side, n) in norms.iter().enumerate() {
                        let r =
                            polynomial::resultant(&fields[side], &[a.into(), b.into()]).unwrap();
                        assert_eq!(n.big(), *r.magnitude(), "{curve} {a} {b} {side}");
                        assert_eq!(model.strings(a, b)[side], r.to_string());
                    }
                    if model.small.is_some() {
                        assert_eq!(
                            norms.map(|n| n.to_u128().unwrap()),
                            u128::forms(&u128::prepare(&model), a, b)
                        );
                    }
                }
            }
        }
        for negative in [false, true] {
            for c in [-1, 1] {
                let u = if negative {
                    -BigInt::from(u128::MAX)
                } else {
                    BigInt::from(u128::MAX)
                };
                let v = BigInt::from(u128::MAX - 2);
                let g = vec![&v * c, u, v];
                let model = Model::new(&g).unwrap();
                for a in [-1_000_000, -1, 0, 1, 1_000_000] {
                    for b in [0, 1, 1_000_000] {
                        assert_eq!(
                            Wide::forms(&Wide::prepare(&model), a, b)[1].big(),
                            *polynomial::resultant(&g, &[a.into(), b.into()])
                                .unwrap()
                                .magnitude()
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn ss256_selected_wide_polynomial_norms_match_exact_resultants() {
        let certificate: polynomial::Certificate = serde_json::from_str(include_str!(
            "../../../fixtures/sieve-fp2-ss256-selected-v3.json"
        ))
        .unwrap();
        let fields = certificate.polynomials().unwrap();
        assert!(fields[1].iter().any(|x| x.bits() > 128));
        let model = Model::new(&fields[1]).unwrap();
        assert_eq!(model.bits(), 320);
        let prepared = Huge::prepare(&model);
        for a in [-1_000_000, -31, -1, 0, 1, 31, 1_000_000] {
            for b in [0, 1, 31, 1_000_000] {
                let actual = Huge::forms(&prepared, a, b);
                for (side, polynomial) in fields.iter().enumerate() {
                    let expected =
                        polynomial::resultant(polynomial, &[a.into(), b.into()]).unwrap();
                    assert_eq!(actual[side].big(), *expected.magnitude(), "{a} {b} {side}");
                }
            }
        }
    }
    #[test]
    fn bucketed_strip_cells_match_scalar_factorization_on_all_five_fields() {
        for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
            let mut job = super::super::tests::job(curve, 4096);
            job.radius = 8;
            job.b_max = 32;
            let original = Context::new(&job).unwrap();
            let (q, r) = original.entries[1]
                .iter()
                .copied()
                .find(|&(p, _)| p > 100)
                .unwrap();
            job.special_q = Some(lattice::Plan::new(1, q.into(), r.into()).unwrap());
            job.method = LATTICE_METHOD.into();
            for shaped in [false, true] {
                job.quadratic_root = shaped;
                let ctx = Context::new(&job).unwrap();
                let form = Wide::prepare(&ctx.model);
                for j in [1, 2, 16, 32, 7] {
                    let lo = ctx.sampling.shift(j) - 8;
                    let s = lattice::block_with::<Wide>(
                        &ctx,
                        &form,
                        job.special_q.as_ref().unwrap(),
                        lo,
                        j,
                        17,
                    )
                    .unwrap();
                    check_cells(&ctx, &s, |i| {
                        ctx.pair(&job, u64::from(j - 1) * job.width() + i as u64)
                    });
                    let partial = lattice::block_with::<Wide>(
                        &ctx,
                        &form,
                        job.special_q.as_ref().unwrap(),
                        lo + 3,
                        j,
                        5,
                    )
                    .unwrap();
                    check_cells(&ctx, &partial, |i| {
                        ctx.pair(&job, u64::from(j - 1) * job.width() + 3 + i as u64)
                    });
                }
            }
        }
    }
    #[test]
    fn root_strip_blocks_match_independent_factorization_on_all_field_widths() {
        for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
            let mut job = super::super::tests::job(curve, 257);
            job.quadratic_root = true;
            job.radius = 16;
            let initial = Context::new(&job).unwrap();
            let ideals: Vec<_> = (0..2)
                .map(|side| {
                    let (q, r) = initial.entries[side]
                        .iter()
                        .copied()
                        .find(|&(q, _)| q > 2)
                        .unwrap();
                    lattice::Plan::new(side, q.into(), r.into()).unwrap()
                })
                .collect();
            for special in std::iter::once(None).chain(ideals.into_iter().map(Some)) {
                job.special_q = special;
                job.method = if job.special_q.is_some() {
                    LATTICE_METHOD
                } else {
                    METHOD
                }
                .into();
                let ctx = Context::new(&job).unwrap();
                let form = Wide::prepare(&ctx.model);
                for j in [1, 2, 15, 32] {
                    let lo = ctx.sampling.shift(j) - 16;
                    let block = match &job.special_q {
                        Some(q) => lattice::block_with::<Wide>(&ctx, &form, q, lo, j, 33).unwrap(),
                        None => block_with::<Wide>(&ctx, &form, lo, j, 33),
                    };
                    check_cells(&ctx, &block, |cell| {
                        ctx.pair(&job, u64::from(j - 1) * job.width() + cell as u64)
                    });
                }
            }
        }
    }
    #[test]
    fn five_limb_blocks_match_independent_factorization_on_large_fields() {
        for curve in ["ss-320", "ss-384", "ss-512"] {
            let mut job = super::super::tests::job(curve, 257);
            job.radius = 8;
            job.b_max = 16;
            let ctx = Context::new(&job).unwrap();
            assert_eq!(ctx.model.bits(), 320, "{curve}");
            let form = Huge::prepare(&ctx.model);
            for b in [1, 2, 15] {
                let block = block_with::<Huge>(&ctx, &form, -8, b, 17);
                check_cells(&ctx, &block, |cell| (-8 + cell as i32, b));
            }
            let (prime, root) = ctx.entries[1]
                .iter()
                .copied()
                .find(|&(prime, _)| prime > 2)
                .unwrap();
            job.special_q = Some(lattice::Plan::new(1, u64::from(prime), u64::from(root)).unwrap());
            job.method = LATTICE_METHOD.into();
            let ctx = Context::new(&job).unwrap();
            let plan = job.special_q.as_ref().unwrap();
            let block = lattice::block_with::<Huge>(&ctx, &form, plan, -8, 1, 17).unwrap();
            check_cells(&ctx, &block, |cell| plan.pair(-8 + cell as i32, 1));
        }
    }
    #[test]
    fn wide_rectangular_and_transformed_sieves_match_scalar_factorization() {
        for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
            let mut job = super::super::tests::job(curve, 257);
            let ctx = Context::new(&job).unwrap();
            let form = Wide::prepare(&ctx.model);
            for b in [1, 2, 15, 1_000_000] {
                for lo in [-16, 999_984] {
                    let sieves = block_with::<Wide>(&ctx, &form, lo, b, 17);
                    check_cells(&ctx, &sieves, |i| (lo + i as i32, b));
                }
            }
            for side in 0..2 {
                let (prime, root) = ctx.entries[side]
                    .iter()
                    .copied()
                    .find(|&(q, _)| q > 2)
                    .unwrap();
                job.special_q =
                    Some(lattice::Plan::new(side, u64::from(prime), u64::from(root)).unwrap());
                job.method = LATTICE_METHOD.into();
                let ctx = Context::new(&job).unwrap();
                let plan = job.special_q.as_ref().unwrap();
                for j in [1, 2, 15] {
                    let sieves =
                        lattice::block_with::<Wide>(&ctx, &form, plan, -16, j, 33).unwrap();
                    check_cells(&ctx, &sieves, |i| plan.pair(-16 + i as i32, j));
                }
            }
        }
    }
    #[test]
    fn wide_large_special_q_sieving_replays_every_forced_valuation() {
        let mut job = super::super::tests::job("ss-256", 257);
        job.radius = 16;
        job.b_max = 16;
        job.method = LATTICE_LARGE_METHOD.into();
        job.large_primes = Some(LargePrimePlan {
            bound: 1_000_000_000_000,
            max_per_side: 2,
            cofactor_work: 1000,
        });
        job.special_q = Some(lattice::Plan::new(1, 1710923, 454).unwrap());
        let ctx = Context::new(&job).unwrap();
        assert!(ctx.forced_special);
        let plan = job.special_q.as_ref().unwrap();
        let form = Wide::prepare(&ctx.model);
        for j in [1, 2, 16] {
            let sieves = lattice::block_with::<Wide>(&ctx, &form, plan, -16, j, 33).unwrap();
            check_cells(&ctx, &sieves, |i| plan.pair(-16 + i as i32, j));
        }
    }
    fn check_cells<N: Norm>(
        ctx: &Context,
        sieves: &[Sieve<N>; 2],
        pair: impl Fn(usize) -> (i32, u32),
    ) {
        for cell in 0..sieves[0].remaining.len() {
            let (a, b) = pair(cell);
            for (side, sieve) in sieves.iter().enumerate() {
                let mut n = if ctx.admissible(a, b) {
                    polynomial::resultant(&ctx.fields[side], &[a.into(), b.into()])
                        .unwrap()
                        .magnitude()
                        .clone()
                } else {
                    BigUint::zero()
                };
                if side == 0 && a & 1 != 0 && b & 1 != 0 {
                    n >>= 1;
                }
                let mut expected = Vec::new();
                if !n.is_zero() {
                    if let Some((q, r, _)) = &sieve.special {
                        let mut exponent = 0;
                        while (&n % *q).is_zero() {
                            n /= *q;
                            exponent += 1;
                        }
                        assert!(exponent > 0);
                        expected.push(Power {
                            prime: *q,
                            root: *r,
                            exponent,
                        });
                    }
                    for &(q, r) in &ctx.entries[side] {
                        if (i128::from(a) + i128::from(b) * i128::from(r)).rem_euclid(i128::from(q))
                            != 0
                        {
                            continue;
                        }
                        let mut e = 0;
                        while (&n % q).is_zero() {
                            n /= q;
                            e += 1;
                        }
                        if e != 0 {
                            expected.push(Power {
                                prime: u64::from(q),
                                root: u64::from(r),
                                exponent: e,
                            });
                        }
                    }
                }
                expected.sort_unstable_by_key(|p| p.prime);
                assert_eq!(sieve.remaining[cell].big(), n, "side={side} a={a} b={b}");
                assert_eq!(sieve.powers(cell), expected, "side={side} a={a} b={b}");
            }
        }
    }
    #[test]
    fn wide_selective_queries_and_repeated_special_powers_preserve_exact_products() {
        let entries = [(3, 0), (5, 0), (7, 0), (11, 0), (65537, 0)];
        let tree = secondary::ProductTree::new(&entries);
        for n in [
            BigUint::from(3u32).pow(100),
            BigUint::from(65537u32).pow(10),
            BigUint::from(3u32).pow(40) * BigUint::from(5u32).pow(40) * 7u32,
            (BigUint::one() << 190) - BigUint::one(),
        ] {
            let mut expected = n.clone();
            let mut powers = Vec::new();
            for (p, _) in entries {
                let mut e = 0;
                while (&expected % p).is_zero() {
                    expected /= p;
                    e += 1;
                }
                if e > 0 {
                    powers.push((p, e));
                }
            }
            let (actual, factors) = Wide::from_big(&n).unwrap().secondary(&tree);
            assert_eq!(actual.big(), expected);
            assert_eq!(factors, powers);
        }
        let p = 999_999_999_989;
        let n = BigUint::from(p).pow(4);
        let mut sieve = Sieve::new(vec![Wide::from_big(&n).unwrap()]);
        sieve.strip_special(p, 1).unwrap();
        assert_eq!(sieve.remaining[0].to_u128(), Some(1));
        assert_eq!(sieve.forced_count(0), 4);
    }
}
