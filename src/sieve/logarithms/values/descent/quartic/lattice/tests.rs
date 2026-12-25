use super::*;
use std::{
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(120),
        Arc::new(AtomicBool::new(false)),
    )
}

#[test]
fn precomputed_frobenius_powers_match_sequential_field_products() {
    for (name, id) in [
        ("ss-128", CurveId::Ss128),
        ("ss-192", CurveId::Ss192),
        ("ss-512", CurveId::Ss512),
    ] {
        let p = Supersingular::new(id).unwrap().p;
        let alpha = polynomial::Certificate::for_curve(name)
            .unwrap()
            .pairing_root()
            .unwrap();
        let powers = Powers::new(&alpha, &p);
        let mut sequential = Fp2::one();
        for i in 0..4 {
            assert_eq!(powers.direct[i], sequential, "{name}: power {i}");
            assert_eq!(powers.conjugate[i], conjugate(&sequential, &p));
            sequential = sequential.multiply(&alpha, &p);
        }
    }
}

#[test]
fn fixed_width_inverse_matches_big_integer_oracle() {
    let mut rng = SplitMix64::new(0x526e_7d42_1049);
    let ss128 = Supersingular::new(CurveId::Ss128).unwrap().p;
    assert_eq!(ss128.bits(), 128);
    for modulus in [3u128, 15, 65537, ss128.to_u128().unwrap(), u128::MAX] {
        for a in
            [0, 1, 2, modulus / 2, modulus - 1]
                .into_iter()
                .chain((0..512).map(|_| {
                    ((u128::from(rng.next_u64()) << 64) | u128::from(rng.next_u64())) % modulus
                }))
        {
            let expected = BigUint::from(a)
                .modinv(&BigUint::from(modulus))
                .and_then(|value| value.to_u128());
            assert_eq!(
                inverse_u128(a, modulus),
                expected,
                "a={a} modulus={modulus}"
            );
        }
    }
}

#[test]
fn ss128_fixed_width_inverse_preserves_exact_reduced_basis() {
    let certificate = polynomial::Certificate::for_curve("ss-128").unwrap();
    let alpha = certificate.pairing_root().unwrap();
    let p = Supersingular::new(CurveId::Ss128).unwrap().p;
    let mut rng = SplitMix64::new(0x1280_5184_2ced);
    for _ in 0..16 {
        let x = Fp2 {
            re: ((BigUint::from(rng.next_u64()) << 64) + rng.next_u64()) % &p,
            im: ((BigUint::from(rng.next_u64()) << 64) + rng.next_u64()) % &p,
        };
        let norm = (&x.re * &x.re + &x.im * &x.im) % &p;
        let inverse = norm.modinv(&p).unwrap();
        let square = x.multiply(&x, &p);
        let target = Fp2 {
            re: square.re * &inverse % &p,
            im: square.im * inverse % &p,
        };
        let powers = Powers::new(&alpha, &p);
        let reference = basis_with_inverse(&powers, &target, &p, &control(), false).unwrap();
        let candidate = basis_with_inverse(&powers, &target, &p, &control(), true).unwrap();
        assert_eq!(candidate, reference);
        assert_eq!(
            basis_with_fixed_projection(&powers, &target, &p, &control(), true).unwrap(),
            reference
        );
        assert_eq!(basis(&alpha, &target, &p, &control()).unwrap(), candidate);
    }
    let powers = Powers::new(&alpha, &p);
    assert_eq!(
        basis_with_fixed_projection(&powers, &Fp2::one(), &p, &control(), true).unwrap(),
        basis_with_inverse(&powers, &Fp2::one(), &p, &control(), true).unwrap()
    );
    let noncanonical = Fp2 {
        re: &p + 1u32,
        im: p.clone(),
    };
    assert_eq!(
        basis_with_fixed_projection(&powers, &noncanonical, &p, &control(), true).unwrap(),
        basis_with_inverse(&powers, &noncanonical, &p, &control(), true).unwrap()
    );
}
fn determinant(b: &Matrix) -> BigInt {
    let mut total = BigInt::zero();
    for a in 0..4 {
        for c in 0..4 {
            for d in 0..4 {
                for e in 0..4 {
                    let permutation = [a, c, d, e];
                    if (0..4).any(|i| (i + 1..4).any(|j| permutation[i] == permutation[j])) {
                        continue;
                    }
                    let inversions = (0..4)
                        .map(|i| {
                            (i + 1..4)
                                .filter(|&j| permutation[i] > permutation[j])
                                .count()
                        })
                        .sum::<usize>();
                    let product = (0..4).fold(BigInt::one(), |v, i| v * &b[i][permutation[i]]);
                    if inversions % 2 == 0 {
                        total += product;
                    } else {
                        total -= product;
                    }
                }
            }
        }
    }
    total
}
// Independent coordinate-vector Gram-Schmidt oracle for the scalar recurrence.
fn reference_gram(basis: &Matrix) -> Result<Gram> {
    let mut orthogonal: [[Rat; 4]; 4] =
        std::array::from_fn(|_| std::array::from_fn(|_| Rat::zero()));
    let mut mu: [[Rat; 4]; 4] = std::array::from_fn(|_| std::array::from_fn(|_| Rat::zero()));
    let mut norms: [Rat; 4] = std::array::from_fn(|_| Rat::zero());
    for i in 0..4 {
        orthogonal[i] = std::array::from_fn(|c| Rat::from_integer(basis[i][c].clone()));
        for j in 0..i {
            let dot = (0..4).fold(Rat::zero(), |sum, c| {
                sum + Rat::from_integer(basis[i][c].clone()) * &orthogonal[j][c]
            });
            mu[i][j] = dot / &norms[j];
            let (earlier, current) = orthogonal.split_at_mut(i);
            for (component, projected) in current[0].iter_mut().zip(&earlier[j]) {
                *component -= &mu[i][j] * projected;
            }
        }
        norms[i] = orthogonal[i].iter().fold(Rat::zero(), |sum, x| sum + x * x);
        if norms[i] <= Rat::zero() {
            return Err("singular reference quartic lattice".into());
        }
    }
    Ok((mu, norms))
}
fn reduce_with_full_gram_replay(mut basis: Matrix, control: &linear::Control) -> Result<Matrix> {
    let delta = Rat::new(3.into(), 4.into());
    let mut k = 1usize;
    while k < 4 {
        control.check()?;
        for j in (0..k).rev() {
            let (mu, _) = reference_gram(&basis)?;
            let q = nearest(&mu[k][j]);
            if !q.is_zero() {
                let row = basis[j].clone();
                for (value, other) in basis[k].iter_mut().zip(row) {
                    *value -= &q * other;
                }
            }
        }
        let (mu, norms) = reference_gram(&basis)?;
        let u = &mu[k][k - 1];
        if norms[k] >= (&delta - u * u) * &norms[k - 1] {
            k += 1;
        } else {
            basis.swap(k, k - 1);
            k = k.saturating_sub(1).max(1);
        }
    }
    Ok(basis)
}
#[test]
fn cached_exact_gram_updates_match_full_replay_at_all_ss_widths() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        let p = Supersingular::new(CurveId::from_str(curve).unwrap())
            .unwrap()
            .p;
        let mut rng = SplitMix64::new(0x934d_65ac);
        for _ in 0..4 {
            let mut input: Matrix = std::array::from_fn(|_| std::array::from_fn(|_| 0.into()));
            input[0][0] = BigInt::from(p.clone());
            for (i, row) in input.iter_mut().enumerate().skip(1) {
                let bytes: Vec<_> = (0..p.bits().div_ceil(64))
                    .flat_map(|_| rng.next_u64().to_le_bytes())
                    .collect();
                row[0] = BigInt::from(BigUint::from_bytes_le(&bytes) % &p);
                row[i] = BigInt::one();
            }
            let c = control();
            let reference = reference_gram(&input).unwrap();
            assert_eq!(gram(&input).unwrap(), reference);
            for pivot in 0..4 {
                let mut permuted = input.clone();
                for row in &mut permuted {
                    row.swap(0, pivot);
                }
                assert_eq!(
                    sparse_initial_gram(&permuted, pivot),
                    integer_gram(&permuted)
                );
            }
            let (lambda, determinants) = fraction_free_gram(&integer_gram(&input)).unwrap();
            for j in 0..4 {
                let previous = if j == 0 {
                    BigInt::one()
                } else {
                    determinants[j - 1].clone()
                };
                assert_eq!(Rat::new(determinants[j].clone(), previous), reference.1[j]);
                for (i, row) in lambda.iter().enumerate().skip(j + 1) {
                    assert_eq!(
                        Rat::new(row[j].clone(), determinants[j].clone()),
                        reference.0[i][j]
                    );
                }
            }
            assert_eq!(
                reduce(input.clone(), integer_gram(&input), &c).unwrap(),
                reduce_with_full_gram_replay(input, &c).unwrap()
            );
        }
    }
}

#[test]
fn adjacent_swap_recurrence_matches_full_gram_at_all_ss_widths() {
    for curve in [
        "ss-36", "ss-52", "ss-68", "ss-128", "ss-192", "ss-224", "ss-256", "ss-320", "ss-384",
        "ss-512",
    ] {
        let p = Supersingular::new(CurveId::from_str(curve).unwrap())
            .unwrap()
            .p;
        let mut rng = SplitMix64::new(0x49c7_2026);
        for _ in 0..4 {
            let mut basis: Matrix = std::array::from_fn(|_| std::array::from_fn(|_| 0.into()));
            basis[0][0] = BigInt::from(p.clone());
            for (i, row) in basis.iter_mut().enumerate().skip(1) {
                let bytes: Vec<_> = (0..p.bits().div_ceil(64))
                    .flat_map(|_| rng.next_u64().to_le_bytes())
                    .collect();
                row[0] = BigInt::from(BigUint::from_bytes_le(&bytes) % &p);
                row[i] = BigInt::one();
            }
            let dots = integer_gram(&basis);
            for k in 1..4 {
                let (mut lambda, mut determinants) = fraction_free_gram(&dots).unwrap();
                swap_fraction_free_gram(&mut lambda, &mut determinants, k).unwrap();
                let mut swapped = basis.clone();
                swapped.swap(k - 1, k);
                assert_eq!(
                    (lambda, determinants),
                    fraction_free_gram(&integer_gram(&swapped)).unwrap(),
                    "curve={curve} k={k}"
                );
            }
        }
    }
}
#[test]
fn exact_rank_four_lattices_preserve_index_kernel_and_lll_shortness_at_all_ss_widths() {
    for curve in [
        "ss-36", "ss-52", "ss-68", "ss-128", "ss-192", "ss-224", "ss-256", "ss-320", "ss-384",
        "ss-512",
    ] {
        let certificate = polynomial::Certificate::for_curve(curve).unwrap();
        let alpha = certificate.pairing_root().unwrap();
        let group = Supersingular::new(CurveId::from_str(curve).unwrap()).unwrap();
        let p = &group.p;
        let mut rng = SplitMix64::new(123);
        let mut targets = vec![
            Fp2::one(),
            Fp2 {
                re: p - 1u32,
                im: BigUint::zero(),
            },
        ];
        for _ in 0..3 {
            let bytes: Vec<_> = (0..p.bits().div_ceil(64))
                .flat_map(|_| rng.next_u64().to_le_bytes())
                .collect();
            let x = Fp2 {
                re: BigUint::from_bytes_le(&bytes) % p,
                im: (BigUint::from_bytes_le(&bytes) + 17u32) % p,
            };
            let inverse = ((&x.re * &x.re + &x.im * &x.im) % p).modinv(p).unwrap();
            let square = x.multiply(&x, p);
            targets.push(Fp2 {
                re: square.re * &inverse % p,
                im: square.im * inverse % p,
            });
        }
        for target in targets {
            let b = basis(&alpha, &target, p, &control()).unwrap();
            assert_eq!(determinant(&b).magnitude(), p);
            for v in &b {
                let value = image(v, &alpha, p);
                assert_eq!(value, target.multiply(&conjugate(&value, p), p));
            }
            for (exact_norm, lift) in candidates(b.clone(), p, false) {
                assert_eq!(exact_norm, norm(&lift));
            }
            let full = candidates(b.clone(), p, true);
            assert!(full.len() >= 40);
            for (exact_norm, lift) in full {
                assert_eq!(exact_norm, norm(&lift));
                let value = image(&lift, &alpha, p);
                assert_eq!(value, target.multiply(&conjugate(&value, p), p));
            }
            let (mu, norms) = gram(&b).unwrap();
            for k in 1..4 {
                for value in mu[k].iter().take(k) {
                    assert!(value.abs() <= Rat::new(1.into(), 2.into()));
                }
                let u = &mu[k][k - 1];
                assert!(norms[k] >= (Rat::new(3.into(), 4.into()) - u * u) * &norms[k - 1]);
            }
            // Independent integer LLL/Hermite bound in dimension four:
            // ||b0||^4 <= 8*det(L), and the Phi8 norm is <= ||b0||^4.
            let square = b[0]
                .iter()
                .fold(BigUint::zero(), |sum, x| sum + x.magnitude().pow(2));
            assert!(square.pow(2) <= p * 8u32);
            assert!(norm(&b[0]) <= square.pow(2));
        }
    }
}
#[test]
fn bounded_quotient_rounding_matches_independent_rational_oracle() {
    let mut rng = SplitMix64::new(0x9734_0f51_2567);
    for bits in [64usize, 96, 128, 256, 512] {
        let denominator = (BigInt::one() << (bits - 1)) + BigInt::from(rng.next_u64() & !1u64);
        let half: BigInt = &denominator >> 1usize;
        for multiple in [1u32, 2, 3, (1 << 20) - 1, 1 << 21] {
            for remainder in [
                BigInt::zero(),
                half.clone(),
                &half + 1u32,
                &denominator - 1u32,
            ] {
                let numerator = &denominator * multiple + remainder;
                for signed in [numerator.clone(), -numerator] {
                    assert_eq!(
                        nearest_fraction(&signed, &denominator),
                        nearest(&Rat::new(signed.clone(), denominator.clone())),
                        "bits={bits} multiple={multiple} numerator={signed}"
                    );
                }
            }
        }
    }
}
#[test]
fn exact_lattice_rounding_and_invalid_or_stopped_inputs_are_bounded() {
    for (n, d, q) in [
        (1, 2, 0),
        (-1, 2, 0),
        (3, 2, 1),
        (-3, 2, -1),
        (4, 3, 1),
        (-5, 3, -2),
        (7, 3, 2),
        (-7, 3, -2),
        (5, 2, 2),
        (-5, 2, -2),
    ] {
        assert_eq!(nearest(&Rat::new(n.into(), d.into())), BigInt::from(q));
        assert_eq!(nearest_fraction(&n.into(), &d.into()), BigInt::from(q));
    }
    let certificate = polynomial::Certificate::for_curve("ss-36").unwrap();
    let alpha = certificate.pairing_root().unwrap();
    let group = Supersingular::new(CurveId::Ss36).unwrap();
    assert!(basis(
        &alpha,
        &Fp2 {
            re: 2u32.into(),
            im: 0u32.into()
        },
        &group.p,
        &control()
    )
    .is_err());
    let stopped = linear::Control::new(
        Instant::now() + Duration::from_secs(10),
        Arc::new(AtomicBool::new(true)),
    );
    assert!(basis(&alpha, &Fp2::one(), &group.p, &stopped).is_err());
    let expired = linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(basis(&alpha, &Fp2::one(), &group.p, &expired).is_err());
}
