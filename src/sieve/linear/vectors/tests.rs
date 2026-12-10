use super::*;
use crate::general::Group;
use ecdlp_core::curves::CurveId;
use std::time::Duration;

fn work(threads: usize) -> Control {
    let mut control = Control::new(
        Instant::now() + Duration::from_secs(120),
        Arc::new(AtomicBool::new(false)),
    );
    control.set_threads(threads).unwrap();
    control
}

fn check<const L: usize>(p: BigUint) {
    let f = Field::<L>::new(&p);
    // Nonintegral chunk count, zeros and residues near the modulus exercise
    // reversed chunk boundaries and full-width Montgomery carries.
    let n = 8195;
    let a: Vec<_> = (0..n)
        .map(|i| {
            if i % 13 == 0 {
                BigUint::zero()
            } else {
                &p - (i % 29 + 1)
            }
        })
        .collect();
    let b: Vec<_> = (0..n).map(|i| BigUint::from(i * 17 + 3)).collect();
    let left: Vec<_> = a.iter().map(|v| f.encode(v)).collect();
    let right: Vec<_> = b.iter().map(|v| f.encode(v)).collect();
    let alpha = &p - 3u32;
    let beta = BigUint::from(7u32);
    let alpha_f = f.encode(&alpha);
    let beta_f = f.encode(&beta);
    let expected = (0..n).fold(BigUint::zero(), |sum, i| (sum + &a[i] * &b[i]) % &p);
    let reverse = (0..n).fold(BigUint::zero(), |sum, i| (sum + &a[i] * &b[n - 1 - i]) % &p);
    for threads in [1, 3] {
        let control = work(threads);
        assert_eq!(control.thread_limit(), threads);
        assert_eq!(
            f.decode(dot(&f, &left, &right, &control).unwrap()),
            expected
        );
        assert_eq!(
            f.decode(dot_reverse(&f, &left, &right, &control).unwrap()),
            reverse
        );
        let mut x = left.clone();
        let mut r = right.clone();
        update_pair(&mut x, &mut r, 2, &control, |base, x, r| {
            for (j, (x, r)) in x.iter_mut().zip(r).enumerate() {
                *x = f.add(*x, f.mul(alpha_f, right[base + j]));
                *r = f.sub(*r, f.mul(beta_f, left[base + j]));
            }
        })
        .unwrap();
        let mut direction = left.clone();
        update(&mut direction, 1, 1, &control, |base, part| {
            for (i, value) in part.iter_mut().enumerate() {
                *value = f.add(right[base + i], f.mul(beta_f, *value));
            }
        })
        .unwrap();
        let mut weighted = left.clone();
        update(&mut weighted, 1, 1, &control, |base, part| {
            for (i, value) in part.iter_mut().enumerate() {
                *value = f.mul(*value, right[base + i]);
            }
        })
        .unwrap();
        for i in 0..n {
            assert_eq!(f.decode(x[i]), (&a[i] + &alpha * &b[i]) % &p);
            assert_eq!(f.decode(r[i]), (&p + &b[i] - (&beta * &a[i] % &p)) % &p);
            assert_eq!(f.decode(direction[i]), (&b[i] + &beta * &a[i]) % &p);
            assert_eq!(f.decode(weighted[i]), &a[i] * &b[i] % &p);
        }
        assert_eq!(control.applications, 0);
    }
}

#[test]
fn controlled_vector_passes_match_independent_integers_at_every_scalar_width() {
    check::<1>(Group::for_curve(CurveId::Ecdlp52).order());
    check::<2>(Group::for_curve(CurveId::Ss128).order());
    check::<3>(Group::for_curve(CurveId::Ss192).order());
    check::<4>(Group::for_curve(CurveId::Ss256).order());
    check::<5>(Group::for_curve(CurveId::Ss320).order());
    check::<6>(Group::for_curve(CurveId::Ss384).order());
    check::<7>(Group::for_curve(CurveId::Ed448).order());
    check::<8>(Group::for_curve(CurveId::Ss512).order());
    check::<9>(Group::for_curve(CurveId::P521).order());
}

#[test]
fn chunked_updates_preserve_complete_rows_at_every_block_width() {
    let p = Group::for_curve(CurveId::Ss128).order();
    let f = Field::<2>::new(&p);
    for threads in [1, 3] {
        let control = work(threads);
        for width in [1, 2, 3, 4, 7, 16] {
            let rows = 4099;
            let mut values = vec![f.one; rows * width];
            update(&mut values, width, width, &control, |base, part| {
                for (row, values) in part.chunks_exact_mut(width).enumerate() {
                    for (lane, value) in values.iter_mut().enumerate() {
                        *value = f.encode(&BigUint::from((base + row) * 23 + lane));
                    }
                }
            })
            .unwrap();
            for row in 0..rows {
                for lane in 0..width {
                    assert_eq!(
                        f.decode(values[row * width + lane]),
                        BigUint::from(row * 23 + lane)
                    );
                }
            }
        }
    }
}

#[test]
fn long_wiedemann_recurrences_replay_across_worker_counts() {
    let f = Field::<1>::new(&101u32.into());
    let mut sequence = vec![0u64; 8201];
    sequence[4096] = 1;
    sequence[8194] = 1;
    for (i, value) in sequence[8195..].iter_mut().enumerate() {
        *value = (3 + i * i * 17) as u64 % 101;
    }
    let encoded: Vec<_> = sequence.iter().map(|&v| f.encode(&v.into())).collect();
    let serial = super::super::minimal(&f, &encoded, &work(1)).unwrap();
    let parallel = super::super::minimal(&f, &encoded, &work(3)).unwrap();
    assert_eq!(serial, parallel);
    let degree = parallel.len() - 1;
    assert!(degree > 4096);
    assert_eq!(parallel.last(), Some(&f.one));
    let coefficients: Vec<_> = parallel
        .iter()
        .rev()
        .map(|&v| f.decode(v).to_u64_digits().first().copied().unwrap_or(0))
        .enumerate()
        .filter(|(_, v)| *v != 0)
        .collect();
    // Independent ordinary integer recurrence, with no field-library operations.
    for t in degree..sequence.len() {
        let sum: u128 = coefficients
            .iter()
            .map(|&(j, v)| u128::from(v) * u128::from(sequence[t - j]))
            .sum();
        assert_eq!(sum % 101, 0);
    }
}

#[test]
fn vector_preflight_and_cancellation_never_accept_partial_passes() {
    let f = Field::<1>::new(&101u32.into());
    let control = work(3);
    let mut a = vec![f.one; 17];
    let mut b = vec![f.one; 16];
    for width in [0, 2, 17] {
        assert!(update(&mut a, width, 1, &control, |_, part| part.fill(Uint::ZERO)).is_err());
        assert_eq!(a, vec![f.one; 17]);
    }
    assert!(update_pair(&mut a, &mut b, 1, &control, |_, a, b| {
        a.fill(Uint::ZERO);
        b.fill(Uint::ZERO);
    })
    .is_err());
    assert_eq!(a, vec![f.one; 17]);
    assert_eq!(b, vec![f.one; 16]);
    assert!(dot(&f, &a, &b, &control).is_err());
    assert_eq!(dot(&f, &[], &[], &control).unwrap(), Uint::ZERO);
    assert_eq!(
        dot_reverse(&f, &[f.one], &[f.one], &control).unwrap(),
        f.one
    );

    for threads in [1, 3] {
        let mut control = work(threads);
        let mut values = vec![Uint::<1>::ZERO; 8195];
        // Stop inside an actual task, without a timing-sensitive sleep.
        assert!(update(&mut values, 1, 1, &control, |base, part| {
            if base == 0 {
                part[0] = f.one;
                control.stop.store(true, Ordering::Relaxed);
            }
        })
        .is_err());
        assert_eq!(values[0], f.one);
        control.stop.store(false, Ordering::Relaxed);
        let mut other = values.clone();
        assert!(
            update_pair(&mut values, &mut other, 2, &control, |base, a, b| {
                if base == 0 {
                    a[0] = Uint::ZERO;
                    b[0] = Uint::ZERO;
                    control.stop.store(true, Ordering::Relaxed);
                }
            })
            .is_err()
        );
        assert_eq!(values[0], Uint::ZERO);
        assert_eq!(other[0], Uint::ZERO);
        assert!(dot(&f, &values, &other, &control).is_err());
        assert!(dot_reverse(&f, &[], &[], &control).is_err());
        control.stop.store(false, Ordering::Relaxed);
        control.deadline = Instant::now();
        assert!(dot(&f, &values, &other, &control).is_err());
        assert!(update(&mut values, 1, 1, &control, |_, _| panic!(
            "expired task ran"
        ))
        .is_err());
        assert_eq!(control.applications, 0);
    }
}
