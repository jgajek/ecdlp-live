use super::*;
use crate::sieve::Coefficient;

fn control() -> Control {
    Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
fn system(rows: &[&[i64]]) -> System {
    System {
        schema: crate::sieve::SYSTEM.into(),
        curve: "ss-36".into(),
        columns: rows[0].len(),
        rows: rows
            .iter()
            .map(|r| {
                r.iter()
                    .enumerate()
                    .map(|(i, &c)| (i, Coefficient::Signed(c)))
                    .collect()
            })
            .collect(),
        rhs: None,
    }
}
#[test]
fn rank_replay_requires_a_complete_basis_and_binds_every_witness_field() {
    let p = BigUint::from(101u32);
    let s = system(&[&[1, 2], &[0, 1], &[2, 1]]);
    let proof = build::<1>(&s, &p, false, 64, 42, &mut control()).unwrap();
    verify::<1>(&s, &p, &proof, &mut control()).unwrap();
    let mut wrong = proof.clone();
    if let Witness::Conjugate { gram, .. } = &mut wrong.witness {
        gram[0] = "0".into();
    }
    assert!(verify::<1>(&s, &p, &wrong, &mut control()).is_err());
    let mut wrong = proof.clone();
    if let Witness::Conjugate { diagonal, .. } = &mut wrong.witness {
        diagonal[0] = "0".into();
    }
    assert!(verify::<1>(&s, &p, &wrong, &mut control()).is_err());
    let mut wrong = proof.clone();
    if let Witness::Conjugate { start, .. } = &mut wrong.witness {
        start.pop();
    }
    assert!(verify::<1>(&s, &p, &wrong, &mut control()).is_err());
    let mut wrong = proof.clone();
    wrong.core_columns += 1;
    assert!(verify::<1>(&s, &p, &wrong, &mut control()).is_err());
    let mut wrong = proof.clone();
    wrong.witness = Witness::Elimination {};
    assert!(verify::<1>(&s, &p, &wrong, &mut control()).is_err());
    let deficient = system(&[&[1, 2], &[2, 4], &[3, 6]]);
    assert!(build::<1>(&deficient, &p, false, 8, 42, &mut control()).is_err());
    assert!(build::<1>(&deficient, &p, true, 8, 42, &mut control()).is_err());
    let identity = system(&[&[1, 0], &[0, 1]]);
    let proof = build::<1>(&identity, &p, true, 8, 42, &mut control()).unwrap();
    assert_eq!(proof.pivots, 2);
    assert!(matches!(proof.witness, Witness::Elimination {}));
    let mut unknown = serde_json::to_value(&proof).unwrap();
    unknown["witness"]["unexpected"] = serde_json::json!(true);
    assert!(serde_json::from_value::<Certificate>(unknown).is_err());
    verify::<1>(&identity, &p, &proof, &mut control()).unwrap();
    let matrix = Matrix::<1>::new(&identity, &p, &control()).unwrap();
    // B=I solves this RHS in one step, but one direction is not a rank-two proof.
    assert!(replay(
        &matrix,
        vec![matrix.f.one; 2],
        vec![matrix.f.one, Uint::ZERO],
        None,
        &mut control()
    )
    .unwrap()
    .is_none());
}

fn dense_rank(rows: &[Vec<i64>], n: usize) -> usize {
    // Independent elementary elimination over F3, with ordinary integer data.
    let mut a = rows.to_vec();
    let mut rank = 0;
    for c in 0..n {
        let Some(pivot) = (rank..a.len()).find(|&r| a[r][c] != 0) else {
            continue;
        };
        a.swap(rank, pivot);
        let inverse = a[rank][c]; // nonzero elements 1 and 2 are their own inverses
        for value in &mut a[rank] {
            *value = *value * inverse % 3;
        }
        let pivot_row = a[rank][c..n].to_vec();
        for row in &mut a[rank + 1..] {
            let scale = row[c];
            for (value, pivot) in row[c..n].iter_mut().zip(&pivot_row) {
                *value = (*value + 3 - scale * pivot % 3) % 3;
            }
        }
        rank += 1;
    }
    rank
}
#[test]
fn exhaustive_small_rectangles_never_certify_a_rank_deficient_matrix() {
    let p = BigUint::from(3u32);
    let mut accepted = 0;
    for (m, n) in [(1usize, 2usize), (2, 1), (2, 2), (3, 2), (2, 3)] {
        for code in 0..3u32.pow((m * n) as u32) {
            let mut digits = code;
            let rows: Vec<Vec<i64>> = (0..m)
                .map(|_| {
                    (0..n)
                        .map(|_| {
                            let x = i64::from(digits % 3);
                            digits /= 3;
                            x
                        })
                        .collect()
                })
                .collect();
            let refs: Vec<_> = rows.iter().map(Vec::as_slice).collect();
            let s = system(&refs);
            let rank = dense_rank(&rows, n);
            for filtered in [false, true] {
                if let Ok(proof) = build::<1>(&s, &p, filtered, 8, 42, &mut control()) {
                    assert_eq!(rank, n);
                    verify::<1>(&s, &p, &proof, &mut control()).unwrap();
                    accepted += 1;
                } else if rank < n {
                    // Failure is expected; it is not itself evidence of rank.
                }
            }
        }
    }
    assert!(accepted > 0);
}
#[test]
fn rank_witnesses_cover_all_subgroup_widths_and_are_limb_width_independent() {
    let s = system(&[&[1, 2, 3], &[0, 1, 4], &[0, 0, 1], &[3, 2, 1], &[2, 5, 7]]);
    fn check<const L: usize>(s: &System, p: &BigUint) {
        let proof = build::<L>(s, p, false, 8, 42, &mut control()).unwrap();
        verify::<L>(s, p, &proof, &mut control()).unwrap();
    }
    for spec in ecdlp_core::curves::ALL_CURVES {
        let p = crate::general::Group::for_curve(spec.id).order();
        let mut input = s.clone();
        input.curve = spec.id.as_str().into();
        match p.bits().div_ceil(64) {
            1 => check::<1>(&input, &p),
            2 => check::<2>(&input, &p),
            3 => check::<3>(&input, &p),
            4 => check::<4>(&input, &p),
            5 => check::<5>(&input, &p),
            6 => check::<6>(&input, &p),
            7 => check::<7>(&input, &p),
            8 => check::<8>(&input, &p),
            9 => check::<9>(&input, &p),
            _ => continue, // The native linear solver currently supports at most nine limbs.
        }
    }
    let p = BigUint::from(101u32);
    let proof = build::<1>(&s, &p, false, 8, 42, &mut control()).unwrap();
    verify::<2>(&s, &p, &proof, &mut control()).unwrap();
    let mut stopped = control();
    stopped.stop.store(true, Ordering::Relaxed);
    assert!(verify::<1>(&s, &p, &proof, &mut stopped).is_err());
}
