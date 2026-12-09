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
#[test]
fn exact_rank_four_lattices_preserve_index_kernel_and_lll_shortness_at_all_ss_widths() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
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
fn exact_lattice_rounding_and_invalid_or_stopped_inputs_are_bounded() {
    for (n, d, q) in [
        (1, 2, 0),
        (-1, 2, 0),
        (3, 2, 1),
        (-3, 2, -1),
        (4, 3, 1),
        (-5, 3, -2),
    ] {
        assert_eq!(nearest(&Rat::new(n.into(), d.into())), BigInt::from(q));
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
