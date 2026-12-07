use super::*;
use ecdlp_core::rho::SplitMix64;

fn reference_mul(a: &[BigUint; 4], b: &[BigUint; 4], p: &BigUint, nu: &BigUint) -> [BigUint; 4] {
    let mut out: [BigUint; 7] = std::array::from_fn(|_| BigUint::zero());
    for i in 0..4 {
        for j in 0..4 {
            out[i + j] += &a[i] * &b[j];
        }
    }
    for i in (4..7).rev() {
        let v = &out[i] * nu;
        out[i - 4] += v;
    }
    std::array::from_fn(|i| &out[i] % p)
}
fn reference_pow(a: &[BigUint; 4], e: &BigUint, p: &BigUint, nu: &BigUint) -> [BigUint; 4] {
    let mut out = [
        BigUint::one(),
        BigUint::zero(),
        BigUint::zero(),
        BigUint::zero(),
    ];
    for i in (0..e.bits()).rev() {
        out = reference_mul(&out, &out, p, nu);
        if e.bit(i) {
            out = reference_mul(&out, a, p, nu);
        }
    }
    out
}
#[test]
fn tower_operations_match_independent_flat_polynomial_arithmetic_at_full_width() {
    let t = Tate::parameters(None).unwrap();
    let f = &t.field;
    let mut rng = SplitMix64::new(42);
    for _ in 0..64 {
        let mut random = || {
            std::array::from_fn(|_| {
                ((BigUint::from(rng.next_u64()) << 64usize) + rng.next_u64()) % &f.p
            })
        };
        let a = random();
        let b = random();
        let (x, y) = (f.encode(&a), f.encode(&b));
        assert_eq!(
            f.decode(f.mul(x, y)),
            reference_mul(&a, &b, &f.p, &f.nonresidue)
        );
        assert_eq!(
            f.decode(f.frobenius(x)),
            reference_pow(&a, &f.p, &f.p, &f.nonresidue)
        );
        assert_eq!(f.mul(x, f.inverse(x).unwrap()), f.one());
        assert_eq!(f.frobenius(f.frobenius(f.frobenius(f.frobenius(x)))), x);
        assert_eq!(
            f.decode(f.inverse(x).unwrap()),
            reference_pow(&a, &(&f.size - 2u32), &f.p, &f.nonresidue)
        );
    }
    assert!(f.inverse(ZERO).is_err());
    assert!(Tower::new(&t.field.p, &BigUint::one()).is_err());
}
#[test]
fn exhaustive_small_extension_square_roots_match_brute_force_images() {
    let (p, nu) = (BigUint::from(5u32), BigUint::from(2u32));
    let f = Tower::new(&p, &nu).unwrap();
    let values: Vec<[BigUint; 4]> = (0..625u32)
        .map(|i| std::array::from_fn(|j| BigUint::from(i / 5u32.pow(j as u32) % 5)))
        .collect();
    let squares: std::collections::BTreeSet<_> = values
        .iter()
        .map(|x| reference_mul(x, x, &p, &nu))
        .collect();
    for value in values {
        let root = f.sqrt(f.encode(&value)).unwrap();
        assert_eq!(root.is_some(), squares.contains(&value));
        if let Some(root) = root {
            let root = f.decode(root);
            assert_eq!(reference_mul(&root, &root, &p, &nu), value);
        }
    }
}
#[test]
fn mnt4_g2_and_tate_pairing_are_nondegenerate_bilinear_and_match_full_denominators() {
    let t = Tate::new().unwrap();
    t.validate_evaluation(t.evaluation).unwrap();
    let f = &t.field;
    let g = t.group.generator();
    let base = t.apply(&g, false).unwrap().unwrap();
    assert_ne!(base, f.one());
    assert_eq!(f.pow(base, &t.n), f.one());
    assert_eq!(t.apply(&g, true).unwrap(), Some(base));
    for k in [2u32, 17, 123456789] {
        let q = t.group.scale(&g, &k.into());
        assert_eq!(t.apply(&q, false).unwrap(), Some(f.pow(base, &k.into())));
        assert_eq!(t.apply(&q, false).unwrap(), t.apply(&q, true).unwrap());
    }
    assert_eq!(t.apply(&Point::Big(BigPoint::Inf), false).unwrap(), None);
    let mut other = Tate::parameters(Some(f.nonresidue.clone())).unwrap();
    other.evaluation = t.scale4(t.evaluation, &17u32.into()).unwrap();
    other.validate_evaluation(other.evaluation).unwrap();
    assert_eq!(
        other.apply(&g, false).unwrap(),
        Some(f.pow(base, &17u32.into()))
    );
    assert_eq!(
        other.apply(&g, false).unwrap(),
        other.apply(&g, true).unwrap()
    );
    let embedded = match &g {
        Point::Big(BigPoint::Affine(x, y)) => Some((f.integer(x), f.integer(y))),
        _ => panic!(),
    };
    assert!(t.validate_evaluation(embedded).is_err());
    let changed = t.evaluation.map(|(x, y)| (f.add(x, f.one()), y));
    assert!(t.validate_evaluation(changed).is_err());
    // Independent full power verifies the easy/hard final-exponent split.
    let a = f.encode(&[2u32.into(), 3u32.into(), 5u32.into(), 7u32.into()]);
    let easy = f.mul(f.frobenius(f.frobenius(a)), f.inverse(a).unwrap());
    assert_eq!(
        f.pow(easy, &((&f.p * &f.p + 1u32) / &t.n)),
        f.pow(a, &((&f.size - 1u32) / &t.n))
    );
}
