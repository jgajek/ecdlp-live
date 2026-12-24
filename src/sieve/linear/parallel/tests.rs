use super::*;
use crate::sieve::{Coefficient, MODULAR_SYSTEM};
use std::time::Duration;

fn work(threads: usize) -> Control {
    let mut control = Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    );
    control.set_threads(threads).unwrap();
    control
}
fn check<const L: usize>(p: BigUint) {
    let rows = (0..128)
        .map(|r| {
            let mut row: Vec<_> = (0..64)
                .map(|i| {
                    (
                        (r * 7 + i) % 97,
                        match i % 4 {
                            0 => Coefficient::Signed(1),
                            1 => Coefficient::Signed(-1),
                            2 => Coefficient::Signed(-7),
                            _ => Coefficient::Residue((&p - 11u32).to_str_radix(16)),
                        },
                    )
                })
                .collect();
            // Exercise combination, cancellation and explicit zero entries.
            row.extend([
                (r * 7 % 97, Coefficient::Signed(3)),
                ((r * 7 + 1) % 97, Coefficient::Signed(1)),
                ((r * 7 + 70) % 97, Coefficient::Signed(0)),
            ]);
            row
        })
        .collect();
    let system = System {
        schema: MODULAR_SYSTEM.into(),
        curve: "ss-128".into(),
        columns: 97,
        rows,
        rhs: None,
    };
    let mut serial = work(1);
    let mut parallel = work(3);
    let matrix = Matrix::<L>::new(&system, &p, &serial).unwrap();
    assert!(serial.pool.is_none());
    assert_eq!(parallel.pool.as_ref().unwrap().current_num_threads(), 3);
    assert!(matrix.transpose.get().is_none());
    for transpose in [false, true, true, false] {
        let (source, target) = if transpose {
            (matrix.rows(), matrix.columns)
        } else {
            (matrix.columns, matrix.rows())
        };
        let raw: Vec<_> = (0..source)
            .map(|i| (&p - 1u32 + BigUint::from(i * 17)) % &p)
            .collect();
        let input: Vec<_> = raw.iter().map(|v| matrix.f.encode(v)).collect();
        let mut expected = vec![BigUint::zero(); target];
        for (row, entries) in system.rows.iter().enumerate() {
            for (column, coefficient) in entries {
                let (from, to) = if transpose {
                    (row, *column)
                } else {
                    (*column, row)
                };
                expected[to] = (&expected[to] + coefficient.residue(&p).unwrap() * &raw[from]) % &p;
            }
        }
        let mut a = vec![matrix.f.one; target];
        let mut b = a.clone();
        matrix
            .apply(&input, &mut a, transpose, &mut serial)
            .unwrap();
        matrix
            .apply(&input, &mut b, transpose, &mut parallel)
            .unwrap();
        assert_eq!(a, b);
        assert_eq!(
            b.iter().map(|&v| matrix.f.decode(v)).collect::<Vec<_>>(),
            expected
        );
        if transpose {
            let cached = matrix.transpose.get().unwrap();
            assert_eq!(cached.indices.len(), matrix.indices.len());
            assert_eq!(cached.values.len(), matrix.values.len());
            assert_eq!(cached.offsets.len(), matrix.columns + 1);
            assert!(std::ptr::eq(cached, matrix.transposed(&parallel).unwrap()));
        }
    }
    assert_eq!(serial.applications, 4);
    assert_eq!(parallel.applications, 4);
}

#[test]
fn parallel_products_match_uncombined_integer_equations_at_all_scalar_widths() {
    use crate::general::Group;
    use ecdlp_core::curves::CurveId;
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
fn transpose_construction_is_retryable_after_cancellation_and_pools_are_bounded() {
    let system = System {
        schema: MODULAR_SYSTEM.into(),
        curve: "ss-128".into(),
        columns: 2,
        rows: vec![vec![
            (0, Coefficient::Signed(2)),
            (1, Coefficient::Signed(-1)),
        ]],
        rhs: None,
    };
    let mut control = work(2);
    assert!(control.set_threads(0).is_err());
    assert!(control.set_threads(257).is_err());
    let matrix = Matrix::<1>::new(&system, &101u32.into(), &control).unwrap();
    let stopped = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(matrix.transposed(&stopped).is_err());
    assert!(matrix.transpose.get().is_none());
    let cached = matrix.transposed(&control).unwrap();
    assert_eq!(cached.indices, [0, 0]);
    assert_eq!(cached.offsets, [0, 1, 2]);
    control.set_threads(1).unwrap();
    assert!(control.pool.is_none());
    let mut output = [Uint::ZERO; 1];
    assert!(matrix.apply(&[], &mut output, false, &mut control).is_err());
    assert_eq!(control.applications, 0);
}

#[test]
fn cancellation_interrupts_a_running_parallel_pass_without_counting_completion() {
    let p = crate::general::Group::for_curve(ecdlp_core::curves::CurveId::P521).order();
    let f = Field::<9>::new(&p);
    let n = 128;
    let matrix = Matrix {
        f,
        columns: n,
        offsets: (0..=n).map(|i| i * n).collect(),
        indices: (0..n * n).map(|i| i % n).collect(),
        values: vec![f.encode(&(&p - 2u32)); n * n],
        transpose: std::sync::OnceLock::new(),
    };
    let mut control = work(2);
    let stop = control.stop.clone();
    // Cancel only after a worker enters the pass, without a timing assumption.
    let gate = Arc::new(std::sync::Barrier::new(2));
    control.parallel_start_gate = Some(gate.clone());
    let thread = std::thread::spawn(move || {
        gate.wait();
        stop.store(true, Ordering::Relaxed);
        gate.wait();
    });
    let result = matrix.apply(
        &vec![f.one; n],
        &mut vec![Uint::ZERO; n],
        false,
        &mut control,
    );
    thread.join().unwrap();
    assert!(result.is_err());
    assert_eq!(control.applications, 0);
}
