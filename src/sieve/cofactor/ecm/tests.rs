use super::*;
use num_traits::ToPrimitive;

fn work(limit: u64) -> Work {
    Work::new(limit, 60, Arc::new(AtomicBool::new(false)))
}
fn prime(n: u32) -> bool {
    n >= 2
        && (2..)
            .take_while(|d| d * d <= n)
            .all(|d| !n.is_multiple_of(d))
}

#[derive(Clone)]
struct Affine {
    p: BigUint,
    a: BigUint,
    b: BigUint,
    base: Option<(BigUint, BigUint)>,
}
impl Affine {
    fn setup(p: &BigUint, sigma: u64) -> Option<Self> {
        let s = BigUint::from(sigma);
        let u = &s * &s - 5u32;
        let v = &s * 4u32;
        let z = v.modpow(&BigUint::from(3u32), p);
        let denominator = BigUint::from(4u32) * u.modpow(&BigUint::from(3u32), p) * &v % p;
        let inv = denominator.modinv(p)?;
        let t = (&v % p + p - (&u % p)) % p;
        let a = (t.modpow(&BigUint::from(3u32), p) * (&u * 3u32 + &v) * inv + p - 2u32) % p;
        let inv_z = z.modinv(p)?;
        let b = &u * &inv_z % p;
        if b.is_zero() || (&a * &a + p - 4u32) % p == BigUint::zero() {
            return None;
        }
        let x = u.modpow(&BigUint::from(3u32), p) * &inv_z % p;
        let y = (&s * &s - 1u32) * (&s * &s - 25u32) * (s.pow(4) - 25u32) * &inv_z % p;
        assert_eq!(&b * &y * &y % p, (&x * &x * &x + &a * &x * &x + &x) % p);
        Some(Self {
            p: p.clone(),
            a,
            b,
            base: Some((x, y)),
        })
    }
    fn add(
        &self,
        left: &Option<(BigUint, BigUint)>,
        right: &Option<(BigUint, BigUint)>,
    ) -> Option<(BigUint, BigUint)> {
        let (Some((x, y)), Some((xx, yy))) = (left, right) else {
            return left.clone().or_else(|| right.clone());
        };
        let p = &self.p;
        let slope = if x == xx {
            if (y + yy) % p == BigUint::zero() {
                return None;
            }
            (x * x * 3u32 + &self.a * x * 2u32 + 1u32) * (&self.b * y * 2u32 % p).modinv(p).unwrap()
                % p
        } else {
            (yy + p - y) * (xx + p - x).modinv(p).unwrap() % p
        };
        let rx = (&self.b * &slope * &slope + p * 3u32 - &self.a - x - xx) % p;
        let ry = (&slope * (x + p - &rx) + p - y) % p;
        Some((rx, ry))
    }
    fn multiply(
        &self,
        point: &Option<(BigUint, BigUint)>,
        mut k: u64,
    ) -> Option<(BigUint, BigUint)> {
        let mut base = point.clone();
        let mut out = None;
        while k != 0 {
            if k & 1 != 0 {
                out = self.add(&out, &base);
            }
            base = self.add(&base, &base);
            k >>= 1;
        }
        out
    }
    fn order(&self, point: &Option<(BigUint, BigUint)>) -> u64 {
        let mut out = None;
        for k in 1..=2 * self.p.to_u64().unwrap() + 2 {
            out = self.add(&out, point);
            if out.is_none() {
                return k;
            }
        }
        panic!("point order exceeds elementary small-field bound")
    }
}

fn compare<const L: usize>(
    arithmetic: &Arithmetic<L>,
    point: Point<L>,
    expected: &Option<(BigUint, BigUint)>,
) {
    let x = arithmetic.field.decode(point.x);
    let z = arithmetic.field.decode(point.z);
    assert!(!x.is_zero() || !z.is_zero(), "invalid projective point");
    match expected {
        None => assert!(z.is_zero()),
        Some((expected_x, _)) => {
            assert!(!z.is_zero());
            assert_eq!(x, expected_x * z % &arithmetic.n);
        }
    }
}
fn field<const L: usize>(p: BigUint, scalars: &[u64]) {
    let arithmetic = Arithmetic::<L>::new(&p);
    let mut checked = 0;
    let mut budget = work(100000000);
    for sigma in 6..18 {
        let expected = Affine::setup(&p, sigma);
        match arithmetic.setup(sigma, &mut budget).unwrap() {
            Setup::Factor(_) => panic!("prime modulus has no proper divisor"),
            Setup::Unusable => assert!(expected.is_none()),
            Setup::Curve(point, a24) => {
                let reference = expected.unwrap();
                compare(&arithmetic, point, &reference.base);
                assert_eq!(
                    (arithmetic.field.decode(a24) * 4u32 + &p - 2u32) % &p,
                    reference.a
                );
                for &scalar in scalars {
                    let native = arithmetic
                        .multiply(point, scalar, a24, &mut budget)
                        .unwrap();
                    compare(
                        &arithmetic,
                        native,
                        &reference.multiply(&reference.base, scalar),
                    );
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}
fn composite_setup<const L: usize>() {
    // Known prime squares exercise composite-modulus inverses without tiny
    // factors that make every Suyama parameter singular before inversion.
    let bits = match L {
        1 => 31usize,
        2 => 61,
        3 => 89,
        4 => 127,
        _ => unreachable!(),
    };
    let prime = (BigUint::one() << bits) - 1u32;
    let n = &prime * &prime;
    let arithmetic = Arithmetic::<L>::new(&n);
    let mut budget = work(1000000);
    let mut checked = 0;
    for sigma in 6..30 {
        match arithmetic.setup(sigma, &mut budget).unwrap() {
            Setup::Curve(point, a24) => {
                let reference = Affine::setup(&n, sigma).unwrap();
                compare(&arithmetic, point, &reference.base);
                assert_eq!(
                    (arithmetic.field.decode(a24) * 4u32 + &n - 2u32) % &n,
                    reference.a
                );
                checked += 1;
            }
            Setup::Factor(g) => assert!(g > BigUint::one() && g < n && &n % g == BigUint::zero()),
            Setup::Unusable => (),
        }
    }
    assert!(checked > 0);
}

#[test]
fn plans_cover_every_stage_two_prime_once_and_stage_one_is_the_exact_lcm() {
    for b1 in [2, 3, 7, 11, 32, 100, 2000] {
        let b2 = b1 * 10;
        let plan = Plan::new(b1, b2, 3).unwrap();
        let mut exponent = BigUint::one();
        for &(q, power) in &plan.powers {
            assert!(prime(q));
            assert!(power <= u64::from(b1));
            assert!(power * u64::from(q) > u64::from(b1));
            exponent *= power;
        }
        let mut lcm = BigUint::one();
        for n in 2..=b1 {
            let n = BigUint::from(n);
            let d = gcd(lcm.clone(), n.clone());
            lcm = lcm / d * n;
        }
        assert_eq!(exponent, lcm);
        assert!(plan.pairs.windows(2).all(|p| p[0] < p[1]));
        for q in b1 + 1..=b2 {
            if !prime(q) {
                continue;
            }
            if q <= HALF as u32 {
                assert!(plan.direct.contains(&q));
            } else {
                let k = (q + D / 2) / D;
                let j = q.abs_diff(k * D) as u16;
                assert!(plan.pairs.contains(&(k, j)));
            }
        }
        for &(k, j) in &plan.pairs {
            assert!(k > 0 && j > 0 && usize::from(j) <= HALF);
            assert_eq!(gcd(BigUint::from(j), BigUint::from(D)), BigUint::one());
            assert!([k * D - u32::from(j), k * D + u32::from(j)]
                .iter()
                .any(|&q| q > b1 && q <= b2 && prime(q)));
        }
        let disabled = Plan::new(b1, b1, 1).unwrap();
        assert!(disabled.direct.is_empty() && disabled.pairs.is_empty());
    }
    for args in [
        (1, 100, 1),
        (20, 19, 1),
        (20, 1000001, 1),
        (20, 100, 0),
        (20, 100, 4097),
    ] {
        assert!(Plan::new(args.0, args.1, args.2).is_err());
    }
}

#[test]
fn suyama_ladders_match_independent_affine_arithmetic_exhaustively_and_at_every_limb_width() {
    for p in [101u32, 103, 107, 127] {
        field::<1>(
            BigUint::from(p),
            &(0..2 * u64::from(p) + 4).collect::<Vec<_>>(),
        );
    }
    let mut widths = std::collections::BTreeSet::new();
    for spec in ecdlp_core::curves::ALL_CURVES {
        let crate::general::Group::Big(c) = crate::general::Group::for_curve(spec.id) else {
            continue;
        };
        let width = c.p.bits().div_ceil(64);
        if width > 4 || !widths.insert(width) {
            continue;
        }
        let scalars = [0, 1, 2, 3, 5, 17, 255, 65537, u64::MAX];
        match width {
            1 => field::<1>(c.p, &scalars),
            2 => field::<2>(c.p, &scalars),
            3 => field::<3>(c.p, &scalars),
            4 => field::<4>(c.p, &scalars),
            _ => unreachable!(),
        }
    }
    assert_eq!(widths.len(), 4);
    composite_setup::<1>();
    composite_setup::<2>();
    composite_setup::<3>();
    composite_setup::<4>();
}

#[test]
fn real_stage_two_finds_a_factor_that_stage_one_and_small_prime_continuation_cannot_find() {
    assert_eq!(SplitMix64::new(13510664003579583317).next_u64(), 4);
    let (p, q, sigma) = (10007u32, 10009u32, 10u64);
    assert!(prime(p) && prime(q));
    let plan = Plan::new(10, 500, 1).unwrap();
    let short = Plan::new(10, 200, 1).unwrap();
    let exponent = plan.powers.iter().map(|p| p.1).product::<u64>();
    assert_eq!(exponent, 2520);
    for (modulus, order) in [(p, 419u64), (q, 821)] {
        let reference = Affine::setup(&BigUint::from(modulus), sigma).unwrap();
        let after = reference.multiply(&reference.base, exponent);
        assert_eq!(reference.order(&after), order);
        assert!(order > HALF as u64);
    }
    let n = BigUint::from(p) * q;
    let arithmetic = Arithmetic::<1>::new(&n);
    let mut budget = work(1000000);
    let Setup::Curve(point, a24) = arithmetic.setup(sigma, &mut budget).unwrap() else {
        panic!("setup must not find the factor");
    };
    let Ok(after) = arithmetic
        .stage_one(point, a24, &plan, &mut budget)
        .unwrap()
    else {
        panic!("stage one must not find the factor");
    };
    assert!(matches!(
        arithmetic.stage_two(after, a24, &short, &mut budget),
        Some(Check::Clear)
    ));
    let Some(Check::Factor(factor)) = arithmetic.stage_two(after, a24, &plan, &mut budget) else {
        panic!("baby/giant stage two must find the factor");
    };
    assert_eq!(factor, BigUint::from(p));
    assert_eq!(&n % factor, BigUint::zero());
}

#[test]
fn batched_gcd_collisions_and_budget_stops_never_return_an_invalid_divisor() {
    let n = BigUint::from(101u32) * 103u32;
    let arithmetic = Arithmetic::<1>::new(&n);
    let f = arithmetic.field;
    let mut budget = work(1000000);
    let left = f.encode(&BigUint::from(101u32));
    let right = f.encode(&BigUint::from(103u32));
    let Some(Check::Factor(g)) =
        arithmetic.terms_gcd(&[left, right], f.mul(left, right), &mut budget)
    else {
        panic!("batch collision must be separated");
    };
    assert!(g == BigUint::from(101u32) || g == BigUint::from(103u32));
    assert!(matches!(
        arithmetic.terms_gcd(&[Uint::ZERO], Uint::ZERO, &mut budget),
        Some(Check::Degenerate)
    ));
    let plan = Plan::new(100, 2000, 16).unwrap();
    for limit in [0, 1, 31, 32, 100, 1000] {
        let mut budget = work(limit);
        let result = arithmetic.ecm(&plan, &mut SplitMix64::new(42), &mut budget);
        assert!(budget.used <= limit);
        if let Some(g) = result {
            assert!(g > BigUint::one() && g < n && &n % g == BigUint::zero());
        }
    }
    let mut budget = work(1000000);
    budget.stop.store(true, Ordering::Relaxed);
    assert!(arithmetic
        .ecm(&plan, &mut SplitMix64::new(42), &mut budget)
        .is_none());
    assert_eq!(budget.used, 0);
    let mut expired = work(1000000);
    expired.deadline = Instant::now();
    assert!(arithmetic
        .ecm(&plan, &mut SplitMix64::new(42), &mut expired)
        .is_none());
    assert_eq!(expired.used, 0);
    let prime = Arithmetic::<1>::new(&BigUint::from(10007u32));
    assert!(prime
        .ecm(&plan, &mut SplitMix64::new(42), &mut work(10000000))
        .is_none());
    for sigma in 6..20 {
        if let Some(g) = arithmetic.ecm_curve(sigma, &plan, &mut work(1000000)) {
            assert!(g > BigUint::one() && g < n && &n % g == BigUint::zero());
        }
    }
}

#[test]
fn parameter_failures_and_a_full_stage_one_batch_recover_proper_factors() {
    // A=0, B=10, P=(2,1) has order 8 modulo 7 and a larger
    // power-of-two order modulo 127. Multiplication by 128 loses both
    // factors at once; only replay inside that prime power separates them.
    let n = BigUint::from(7u32 * 127);
    let arithmetic = Arithmetic::<1>::new(&n);
    let f = arithmetic.field;
    let point = Point {
        x: f.encode(&BigUint::from(2u32)),
        z: f.one,
    };
    let a24 = f.encode(&((&n + 1u32) / 2u32));
    for (p, order) in [(7u32, 8u64), (127, 0)] {
        let reference = Affine {
            p: BigUint::from(p),
            a: BigUint::zero(),
            b: BigUint::from(10u32) % p,
            base: Some((BigUint::from(2u32), BigUint::one())),
        };
        let actual = reference.order(&reference.base);
        if order != 0 {
            assert_eq!(actual, order);
        } else {
            assert!(actual > 8 && 128 % actual == 0);
        }
    }
    let plan = Plan::new(128, 128, 1).unwrap();
    assert_eq!(plan.powers[0], (2, 128));
    let mut budget = work(1000000);
    let killed = arithmetic.multiply(point, 128, a24, &mut budget).unwrap();
    assert_eq!(arithmetic.divisor(killed.z, &mut budget), Some(n));
    let Some(Err(Check::Factor(g))) = arithmetic.stage_one(point, a24, &plan, &mut budget) else {
        panic!("prime-power replay must recover the factor");
    };
    assert_eq!(g, BigUint::from(7u32));
    for (n, expected) in [(31u32 * 37, 31u32), (7 * 101, 7)] {
        let arithmetic = Arithmetic::<1>::new(&BigUint::from(n));
        let Some(Setup::Factor(g)) = arithmetic.setup(6, &mut work(1000)) else {
            panic!("parameter gcd should expose a factor");
        };
        assert_eq!(g, BigUint::from(expected));
    }
    let arithmetic = Arithmetic::<1>::new(&BigUint::from(7u32 * 13));
    assert!(matches!(
        arithmetic.setup(6, &mut work(1000)),
        Some(Setup::Unusable)
    ));
    let (p, q) = (1009u32, 1013u32);
    let n = BigUint::from(p) * q;
    let arithmetic = Arithmetic::<1>::new(&n);
    let plan = Plan::new(100, 100, 1).unwrap();
    assert!(plan.powers.len() < STAGE1_BATCH);
    let mut recovered = false;
    for sigma in 6..60 {
        let Some(Setup::Curve(point, a24)) = arithmetic.setup(sigma, &mut work(1000000)) else {
            continue;
        };
        let mut budget = work(1000000);
        let mut terminal = point;
        for &(_, power) in &plan.powers {
            terminal = arithmetic
                .multiply(terminal, power, a24, &mut budget)
                .unwrap();
        }
        if arithmetic.divisor(terminal.z, &mut budget) != Some(n.clone()) {
            continue;
        }
        let Some(Err(Check::Factor(g))) = arithmetic.stage_one(point, a24, &plan, &mut budget)
        else {
            continue;
        };
        assert!(g > BigUint::one() && g < n && &n % g == BigUint::zero());
        for modulus in [p, q] {
            let reference = Affine::setup(&BigUint::from(modulus), sigma).unwrap();
            let mut after = reference.base.clone();
            for &(_, power) in &plan.powers {
                after = reference.multiply(&after, power);
            }
            assert!(after.is_none());
        }
        recovered = true;
        break;
    }
    assert!(
        recovered,
        "must separate a batch that vanished modulo both prime factors"
    );
}
