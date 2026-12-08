use super::*;
mod replay;
use std::{
    fs::OpenOptions,
    io::{Read, Seek, SeekFrom, Write},
};
pub(super) fn job(curve: &str, bound: u32) -> Manifest {
    // Construct through the same verified public file boundary used by clients.
    let poly = polynomial::Certificate::for_curve(curve).unwrap();
    let base = FactorBase::construct(poly, bound).unwrap();
    let fields = base.polynomial().polynomials().unwrap();
    Manifest {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        factor_base: base.into(),
        radius: 32,
        b_max: 32,
        quadratic_denominator: denominator(&fields[1]),
        large_primes: None,
        special_q: None,
        cofactor_seed: None,
        quadratic_root: false,
        quadratic_exceptions: None,
        b_min: None,
    }
}
#[test]
fn row_band_positions_equal_the_original_grid_at_every_supported_width() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        for mode in 0..3 {
            let mut whole = job(curve, 257);
            if mode == 1 {
                let entries = whole.factor_base.entries(1);
                let (q, r) = entries[0];
                whole.special_q = Some(lattice::Plan::new(1, q.into(), r.into()).unwrap());
                whole.method = LATTICE_METHOD.into();
            }
            if mode == 2 {
                whole.quadratic_root = true;
            }
            let all = Context::new(&whole).unwrap();
            let mut band = whole.clone();
            band.b_min = Some(17);
            band.b_max = 24;
            let selected = Context::new(&band).unwrap();
            assert_eq!(band.total(), 8 * whole.width());
            for index in 0..band.total() {
                assert_eq!(
                    selected.pair(&band, index),
                    all.pair(&whole, index + 16 * whole.width())
                );
            }
            assert_ne!(band.digest().unwrap(), whole.digest().unwrap());
            for invalid in [0, 25, 1_000_001] {
                band.b_min = Some(invalid);
                assert!(Context::new(&band).is_err());
            }
        }
    }
}
#[test]
fn exceptional_sieving_preserves_complete_norms_on_all_widths() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        let mut job = job(curve, 4096);
        job.quadratic_exceptions = Some(exceptional::Version::MaximalOrderAntiV1);
        let ctx = Context::new(&job).unwrap();
        let form = Wide::prepare(&ctx.model);
        let mut hits = 0;
        for b in 1..=16 {
            let sieves = block_with::<Wide>(&ctx, &form, -16, b, 33);
            for cell in 0..33 {
                let a = cell as i32 - 16;
                let n = Wide::forms(&form, a, b)[1].big();
                if !ctx.admissible(a, b) {
                    assert_eq!(sieves[1].remaining[cell], Wide::from_u128(0));
                    continue;
                }
                let mut product = sieves[1].remaining[cell].big();
                for power in sieves[1].powers(cell) {
                    product *= BigUint::from(power.prime).pow(power.exponent);
                    if let Some(rule) = ctx.exceptions.as_ref().unwrap().rule(power.prime).unwrap()
                    {
                        rule.contribution(a, b, power.exponent).unwrap();
                        hits += 1;
                    }
                }
                assert_eq!(product, n, "{curve} at ({a},{b})");
                for &(p, _) in &ctx.exceptional_primes {
                    assert_ne!(&sieves[1].remaining[cell].big() % p, BigUint::zero());
                }
            }
        }
        assert!(hits > 0, "no exceptional cases for {curve}");
    }
}
#[test]
fn verified_batch_base_is_object_bound_and_preserves_all_job_validation() {
    let original = job("ss-128", 257);
    let proof = VerifiedBase::new(original.base().clone()).unwrap();
    assert!(proof.context(&original).is_ok());
    let mut copied = original.clone();
    // Even equal bytes do not transfer a proof to a separately mutable object.
    Arc::make_mut(&mut copied.factor_base);
    assert!(Context::new(&copied).is_ok());
    assert!(proof.context(&copied).is_err());
    let mut serialized = serde_json::to_value(original.base()).unwrap();
    serialized["sides"][0]["ordinary"][0]["roots"][0] = 0.into();
    let forged: FactorBase = serde_json::from_value(serialized).unwrap();
    assert!(VerifiedBase::new(Arc::new(forged)).is_err());
    for kind in 0..7 {
        let mut invalid = original.clone();
        match kind {
            0 => invalid.radius = 0,
            1 => invalid.method = "unchecked".into(),
            2 => invalid.quadratic_denominator.norm = "0".into(),
            3 => invalid.cofactor_seed = Some(CofactorSeed::NormV1),
            4 => {
                invalid.special_q = Some(lattice::Plan::new(1, 101, 0).unwrap());
                invalid.method = LATTICE_METHOD.into();
            }
            5 => {
                invalid.quadratic_root = true;
                invalid.radius = 1_000_000;
                invalid.b_max = 1_000_000;
            }
            _ => {
                invalid.method = LARGE_METHOD.into();
                invalid.large_primes = Some(LargePrimePlan {
                    bound: 1000,
                    max_per_side: 4,
                    cofactor_work: 1000,
                });
            }
        }
        assert!(Arc::ptr_eq(original.base(), invalid.base()));
        assert!(proof.context(&invalid).is_err(), "invalid job kind {kind}");
    }
}
pub(super) fn rows(job: &Manifest, ctx: &Context) -> Vec<Row> {
    let mut out = Vec::new();
    for b in 1..=job.b_max {
        let lo = -(job.radius as i32);
        let len = job.width() as usize;
        let s = block(ctx, lo, b, len);
        for cell in 0..len {
            if s.iter().all(|x| x.remaining[cell] == 1) {
                let a = lo + cell as i32;
                let row = Row {
                    index: u64::from(b - 1) * job.width() + cell as u64,
                    a,
                    b,
                    forms: ctx.forms(a, b).map(|x| x.to_string()),
                    powers: s.each_ref().map(|x| x.powers(cell)),
                    quartic_two_exponent: u32::from(a & 1 != 0 && b & 1 != 0),
                    quadratic_denominator_exponent: -1,
                    full_maps: ctx.vectors(a, b).unwrap(),
                };
                ctx.verify(job, &row).unwrap();
                out.push(row);
            }
        }
    }
    out
}

#[test]
fn verification_keeps_search_cache_lazy_and_cached_inverse_alignment_is_exact() {
    let mut job = job("ss-36", 10000);
    let collector = Context::new(&job).unwrap();
    let saved = rows(&job, &collector);
    assert!(!saved.is_empty());
    assert!(collector.sieve.get().is_some());
    let verifier = Context::new(&job).unwrap();
    assert!(verifier.sieve.get().is_none());
    for row in saved.iter().take(8) {
        verifier.verify(&job, row).unwrap();
    }
    assert!(verifier.sieve.get().is_none());
    let (q, r) = verifier.entries[1]
        .iter()
        .copied()
        .find(|&(q, _)| q > 2)
        .unwrap();
    job.method = LATTICE_METHOD.into();
    job.special_q = Some(lattice::Plan::new(1, q.into(), r.into()).unwrap());
    let lattice = Context::new(&job).unwrap();
    assert!(lattice.sieve.get().is_none());
    let cache = lattice.sieve();
    assert!(cache.lattice.is_some());
    assert!(std::ptr::eq(cache, lattice.sieve()));
    for side in 0..2 {
        assert_eq!(cache.inverse[side].len(), lattice.entries[side].len());
        for (&(p, _), &inv) in lattice.entries[side].iter().zip(&cache.inverse[side]) {
            assert_eq!(
                if p & 1 == 0 {
                    0
                } else {
                    u64::from(p).wrapping_mul(inv)
                },
                u64::from(p & 1)
            );
        }
    }
}

#[test]
fn quadratic_collection_matches_exact_smoothness_without_quartic_restrictions() {
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let both = job(curve, 10000);
        let mut quadratic = both.clone();
        quadratic.method = QUADRATIC_METHOD.into();
        let ctx = Context::new(&quadratic).unwrap();
        let found = rows(&quadratic, &ctx);
        let positions: BTreeSet<_> = found.iter().map(|r| r.index).collect();
        let mut extra = false;
        for index in 0..quadratic.total() {
            let (a, b) = ctx.pair(&quadratic, index);
            let mut norm = polynomial::resultant(&ctx.fields[1], &[a.into(), b.into()])
                .unwrap()
                .magnitude()
                .to_u128()
                .unwrap();
            let admissible = ctx.admissible(a, b) && ctx.ordinary_norm(norm);
            for &(q, r) in &ctx.entries[1] {
                if (i64::from(a) + i64::from(b) * i64::from(r)).rem_euclid(i64::from(q)) == 0 {
                    while norm != 0 && norm.is_multiple_of(u128::from(q)) {
                        norm /= u128::from(q);
                    }
                }
            }
            assert_eq!(
                positions.contains(&index),
                admissible && norm == 1,
                "{curve} {a},{b}"
            );
        }
        let old = Context::new(&both).unwrap();
        for row in found {
            assert!(row.powers[0].is_empty() && row.full_maps[0].is_empty());
            assert!(quadratic.require_two_sided().is_err());
            if !old_block_accepts(&old, row.a, row.b) {
                extra = true;
            }
            let mut bad = row.clone();
            bad.full_maps[0] = vec!["0".into(); 4];
            assert!(ctx.verify(&quadratic, &bad).is_err());
            bad = row;
            bad.powers[0].push(Power {
                prime: 17,
                root: 2,
                exponent: 1,
            });
            assert!(ctx.verify(&quadratic, &bad).is_err());
        }
        if curve == "ss-36" {
            assert!(extra);
        }
    }
}
fn old_block_accepts(ctx: &Context, a: i32, b: u32) -> bool {
    block(ctx, a, b, 1).iter().all(|s| s.remaining[0] == 1)
}

#[test]
fn selective_side_product_queries_and_dense_fallback_preserve_every_surviving_factor() {
    for curve in ["ss-36", "ss-52", "ss-128"] {
        for large in [false, true] {
            let mut job = job(curve, 10000);
            if large {
                job.method = LARGE_METHOD.into();
                job.large_primes = Some(LargePrimePlan {
                    bound: if curve == "ss-128" {
                        1000000000000
                    } else {
                        1000000000
                    },
                    max_per_side: 2,
                    cofactor_work: 100000,
                });
            }
            let reference = Context::new(&job).unwrap();
            for side in 0..2 {
                let mut first = Context::new(&job).unwrap();
                first.secondary =
                    Some((side, secondary::ProductTree::new(&first.entries[1 - side])));
                let (mut sparse, mut dense) = (false, false);
                for b in 1..=32 {
                    let full = block(&reference, -32, b, 65);
                    let filtered = block(&first, -32, b, 65);
                    let count = full[side]
                        .remaining
                        .iter()
                        .filter(|&&n| n != 0 && n <= first.survivor_cap)
                        .count();
                    sparse |= count <= 64;
                    dense |= count > 64;
                    assert_eq!(full[side].remaining, filtered[side].remaining);
                    for cell in 0..65 {
                        if full[side].remaining[cell] != 0
                            && full[side].remaining[cell] <= first.survivor_cap
                        {
                            assert_eq!(
                                full[1 - side].remaining[cell],
                                filtered[1 - side].remaining[cell],
                                "{curve} b={b} cell={cell} first={side}"
                            );
                            assert_eq!(
                                full[1 - side].powers(cell),
                                filtered[1 - side].powers(cell)
                            );
                        }
                    }
                }
                assert!(sparse);
                if large {
                    assert!(dense);
                }
            }
        }
    }
}

#[test]
fn quadratic_large_prime_acceptance_ignores_quartic_cofactors_but_replays_quadratic_factors() {
    let mut job = job("ss-36", 100);
    job.method = QUADRATIC_LARGE_METHOD.into();
    job.large_primes = Some(LargePrimePlan {
        bound: 100000,
        max_per_side: 2,
        cofactor_work: 100000,
    });
    let ctx = Context::new(&job).unwrap();
    let batch = cofactor::Batch::new().unwrap();
    let worker = Cofactoring {
        batch: &batch,
        deadline: Instant::now() + Duration::from_secs(60),
        stop: Arc::new(AtomicBool::new(false)),
    };
    let (a, b) = (13, 8);
    let index = u64::from(b - 1) * job.width() + (a + job.radius as i32) as u64;
    let sieves = block(&ctx, a, b, 1);
    let Candidate::Accepted(powers) =
        candidate(&ctx, &job, &sieves, 0, index, Some(&worker)).unwrap()
    else {
        panic!("quadratic factors should be accepted")
    };
    let mut row = Row {
        index,
        a,
        b,
        forms: ctx.forms(a, b).map(|n| n.to_string()),
        powers,
        quartic_two_exponent: 0,
        quadratic_denominator_exponent: -1,
        full_maps: ctx.vectors(a, b).unwrap(),
    };
    ctx.verify(&job, &row).unwrap();
    assert!(row.powers[0].is_empty());
    assert_eq!(
        row.powers[1].iter().map(|p| p.prime).collect::<Vec<_>>(),
        [829, 54541]
    );
    row.powers[1][0].exponent += 1;
    assert!(ctx.verify(&job, &row).is_err());
    worker.stop.store(true, Ordering::Relaxed);
    assert!(matches!(
        candidate(&ctx, &job, &sieves, 0, index, Some(&worker)).unwrap(),
        Candidate::Stopped
    ));
}

#[test]
fn large_prime_candidates_match_exact_trial_factoring_and_keep_stopped_cursor() {
    let mut job = job("ss-36", 100);
    job.radius = 16;
    job.b_max = 16;
    job.method = LARGE_METHOD.into();
    job.large_primes = Some(LargePrimePlan {
        bound: 10000,
        max_per_side: 2,
        cofactor_work: 100000,
    });
    let ctx = Context::new(&job).unwrap();
    let batch = cofactor::Batch::new().unwrap();
    let worker = Cofactoring {
        batch: &batch,
        deadline: Instant::now() + Duration::from_secs(60),
        stop: Arc::new(AtomicBool::new(false)),
    };
    let primes = super::super::factor_base::primes(10000).unwrap();
    let mut accepted = 0;
    let mut doubles = 0;
    for b in 1..=job.b_max {
        let lo = -(job.radius as i32);
        let sieves = block(&ctx, lo, b, job.width() as usize);
        for cell in 0..job.width() as usize {
            let a = lo + cell as i32;
            let index = u64::from(b - 1) * job.width() + cell as u64;
            let forms = ctx.forms(a, b);
            let mut eligible = ctx.admissible(a, b) && ctx.ordinary_norm(forms[1].unsigned_abs());
            let mut counts = [0u32; 2];
            for side in 0..2 {
                let mut n = forms[side].unsigned_abs();
                if side == 0 && a & 1 != 0 && b & 1 != 0 {
                    n /= 2;
                }
                for &p in &primes {
                    while n != 0 && n.is_multiple_of(u128::from(p)) {
                        n /= u128::from(p);
                        counts[side] += u32::from(p > 100);
                    }
                }
                eligible &= n == 1 && counts[side] <= 2;
            }
            let result = candidate(&ctx, &job, &sieves, cell, index, Some(&worker)).unwrap();
            assert_eq!(
                matches!(result, Candidate::Accepted(_)),
                eligible,
                "({a},{b})"
            );
            if let Candidate::Accepted(powers) = result {
                let row = Row {
                    index,
                    a,
                    b,
                    forms: forms.map(|n| n.to_string()),
                    powers,
                    quartic_two_exponent: u32::from(a & 1 != 0 && b & 1 != 0),
                    quadratic_denominator_exponent: -1,
                    full_maps: ctx.maps.vectors(a, b).unwrap(),
                };
                ctx.verify(&job, &row).unwrap();
                accepted += 1;
                doubles += usize::from(counts.contains(&2));
            }
        }
    }
    assert!(accepted > 0);
    assert!(doubles > 0);
    // Find a genuine residual candidate and stop before attempting it.
    let sieves = block(&ctx, -16, 1, 33);
    let cell = (0..33)
        .find(|&i| {
            sieves.iter().any(|s| s.remaining[i] > 1)
                && sieves
                    .iter()
                    .all(|s| s.remaining[i] > 0 && s.remaining[i] <= 10000u128.pow(2))
                && ctx.ordinary_norm(ctx.forms(-16 + i as i32, 1)[1].unsigned_abs())
        })
        .unwrap();
    worker.stop.store(true, Ordering::Relaxed);
    assert!(matches!(
        candidate(&ctx, &job, &sieves, cell, cell as u64, Some(&worker)).unwrap(),
        Candidate::Stopped
    ));
}

#[test]
fn triple_large_prime_candidates_match_trial_division_including_repeated_factors() {
    let mut job = job("ss-36", 10);
    job.radius = 16;
    job.b_max = 16;
    job.method = LARGE_METHOD.into();
    job.large_primes = Some(LargePrimePlan {
        bound: 100000,
        max_per_side: 3,
        cofactor_work: 100000,
    });
    let ctx = Context::new(&job).unwrap();
    let batch = cofactor::Batch::new().unwrap();
    let worker = Cofactoring {
        batch: &batch,
        deadline: Instant::now() + Duration::from_secs(60),
        stop: Arc::new(AtomicBool::new(false)),
    };
    let primes = super::super::factor_base::primes(100000).unwrap();
    let mut triples = 0;
    for b in 1..=job.b_max {
        let lo = -(job.radius as i32);
        let sieves = block(&ctx, lo, b, job.width() as usize);
        for cell in 0..job.width() as usize {
            let a = lo + cell as i32;
            let index = u64::from(b - 1) * job.width() + cell as u64;
            let forms = ctx
                .fields
                .each_ref()
                .map(|f| polynomial::resultant(f, &[a.into(), b.into()]).unwrap());
            let mut eligible =
                ctx.admissible(a, b) && ctx.ordinary_norm(forms[1].magnitude().to_u128().unwrap());
            let mut counts = [0; 2];
            for side in 0..2 {
                let mut n = forms[side].magnitude().to_u128().unwrap();
                if side == 0 && a & 1 != 0 && b & 1 != 0 {
                    n /= 2;
                }
                for &p in &primes {
                    while n != 0 && n.is_multiple_of(u128::from(p)) {
                        n /= u128::from(p);
                        counts[side] += u32::from(p > 10);
                    }
                }
                eligible &= n == 1 && counts[side] <= 3;
            }
            let result = candidate(&ctx, &job, &sieves, cell, index, Some(&worker)).unwrap();
            assert_eq!(
                matches!(result, Candidate::Accepted(_)),
                eligible,
                "({a},{b})"
            );
            if let Candidate::Accepted(powers) = result {
                let row = Row {
                    index,
                    a,
                    b,
                    forms: forms.map(|n| n.to_string()),
                    powers,
                    quartic_two_exponent: u32::from(a & 1 != 0 && b & 1 != 0),
                    quadratic_denominator_exponent: -1,
                    full_maps: ctx.maps.vectors(a, b).unwrap(),
                };
                ctx.verify(&job, &row).unwrap();
                triples += usize::from(counts.contains(&3));
            }
        }
    }
    assert!(triples > 0);
}

#[test]
fn triple_large_prime_caps_include_all_forced_q_powers_without_overflow() {
    for maximum in 1..=3 {
        let mut job = job("ss-36", 10);
        job.method = LATTICE_LARGE_METHOD.into();
        job.large_primes = Some(LargePrimePlan {
            bound: 100000,
            max_per_side: maximum,
            cofactor_work: 100000,
        });
        let plan = lattice::Plan::new(0, 17, 9).unwrap();
        job.special_q = Some(plan.clone());
        let ctx = Context::new(&job).unwrap();
        let index = job.width() + u64::from(job.radius - 1);
        assert_eq!(ctx.pair(&job, index), (13, 8));
        let sieves = lattice::block_with::<u128>(
            &ctx,
            &<u128 as Norm>::prepare(&ctx.model),
            &plan,
            -1,
            2,
            1,
        )
        .unwrap();
        assert_eq!(sieves[0].forced_count(0), 2);
        assert_eq!(
            ctx.residual_cap(&sieves[0], 0),
            match maximum {
                1 => 0,
                2 => 1,
                _ => 100000,
            }
        );
        let batch = cofactor::Batch::new().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = Cofactoring {
            batch: &batch,
            deadline: Instant::now() + Duration::from_secs(60),
            stop: stop.clone(),
        };
        assert_eq!(
            matches!(
                candidate(&ctx, &job, &sieves, 0, index, Some(&worker)).unwrap(),
                Candidate::Accepted(_)
            ),
            maximum == 3
        );
        if maximum == 3 {
            stop.store(true, Ordering::Relaxed);
            assert!(matches!(
                candidate(&ctx, &job, &sieves, 0, index, Some(&worker)).unwrap(),
                Candidate::Stopped
            ));
        }
    }
    let mut job = job("ss-256", 17);
    job.method = LARGE_METHOD.into();
    job.large_primes = Some(LargePrimePlan {
        bound: 1000000000000,
        max_per_side: 3,
        cofactor_work: 100000,
    });
    let ctx = Context::new(&job).unwrap();
    assert_eq!(ctx.survivor_cap, 10u128.pow(36));
    assert_eq!(
        Wide::from_u128(ctx.survivor_cap).big(),
        BigUint::from(10u32).pow(36)
    );
}

#[test]
fn large_prime_verification_counts_multiplicity_and_handles_full_width_roots() {
    // (13,8) has quartic norm 17^2*113 and quadratic norm 829*54541.
    let mut job = job("ss-36", 100);
    job.method = LARGE_METHOD.into();
    job.large_primes = Some(LargePrimePlan {
        bound: 100000,
        max_per_side: 2,
        cofactor_work: 100000,
    });
    let ctx = Context::new(&job).unwrap();
    let (a, b) = (13, 8);
    let mut row = Row {
        index: u64::from(b - 1) * job.width() + (a + job.radius as i32) as u64,
        a,
        b,
        forms: ctx.forms(a, b).map(|x| x.to_string()),
        powers: [
            vec![
                Power {
                    prime: 17,
                    root: 9,
                    exponent: 2,
                },
                Power {
                    prime: 113,
                    root: 69,
                    exponent: 1,
                },
            ],
            vec![
                Power {
                    prime: 829,
                    root: 102,
                    exponent: 1,
                },
                Power {
                    prime: 54541,
                    root: 6816,
                    exponent: 1,
                },
            ],
        ],
        quartic_two_exponent: 0,
        quadratic_denominator_exponent: -1,
        full_maps: ctx.maps.vectors(a, b).unwrap(),
    };
    ctx.verify(&job, &row).unwrap();
    let mut too_small = job.clone();
    too_small.large_primes.as_mut().unwrap().max_per_side = 1;
    assert!(ctx.verify(&too_small, &row).is_err());
    let mut lower_base = job.clone();
    lower_base.factor_base =
        FactorBase::construct(polynomial::Certificate::for_curve("ss-36").unwrap(), 10)
            .unwrap()
            .into();
    let smaller = Context::new(&lower_base).unwrap();
    assert!(smaller.verify(&lower_base, &row).is_err()); // Three factors, not two distinct primes.
    lower_base.large_primes.as_mut().unwrap().max_per_side = 3;
    Context::new(&lower_base)
        .unwrap()
        .verify(&lower_base, &row)
        .unwrap();
    row.powers[1][0].root += 1;
    assert!(ctx.verify(&job, &row).is_err());
    let wide = Context::new(&super::tests::job("ss-128", 17)).unwrap();
    assert!(wide.large_ideal(0, 999999999961, 170291608419));
    assert!(!wide.large_ideal(0, 999999999961, 170291608420));
    assert!(!wide.prime(3215031751));
}
#[test]
fn sieve_matches_independent_trial_division_and_resultants() {
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let job = job(curve, if curve == "ss-36" { 10000 } else { 500 });
        let ctx = Context::new(&job).unwrap();
        let found = rows(&job, &ctx);
        let positions: BTreeSet<_> = found.iter().map(|r| r.index).collect();
        for index in 0..job.total() {
            let (a, b) = ctx.pair(&job, index);
            let input = [a.into(), b.into()];
            let mut norms = ctx.fields.each_ref().map(|f| {
                polynomial::resultant(f, &input)
                    .unwrap()
                    .magnitude()
                    .to_u128()
                    .unwrap()
            });
            assert_eq!(norms, ctx.forms(a, b).map(i128::unsigned_abs));
            let mut smooth = ctx.admissible(a, b) && ctx.ordinary_norm(norms[1]);
            if a & 1 != 0 && b & 1 != 0 {
                assert_eq!(norms[0] % 4, 2);
                norms[0] /= 2;
            }
            for (side, n) in norms.iter_mut().enumerate() {
                for &(q, r) in &ctx.entries[side] {
                    if (i64::from(a) + i64::from(b) * i64::from(r)).rem_euclid(i64::from(q)) == 0 {
                        while *n != 0 && *n % u128::from(q) == 0 {
                            *n /= u128::from(q);
                        }
                    }
                }
                smooth &= *n == 1;
            }
            assert_eq!(positions.contains(&index), smooth, "{curve} ({a},{b})");
        }
        if curve == "ss-36" {
            assert!(found.len() > 10);
            assert!(found.iter().any(|r| r.quartic_two_exponent == 1));
        }
    }
}

#[test]
fn segmented_and_resumed_blocks_match_and_norms_cover_grid_extremes() {
    let small_job = job("ss-36", 10000);
    let ctx = Context::new(&small_job).unwrap();
    let lo = -5000;
    let width = 10001;
    let full = block(&ctx, lo, 1, width);
    for start in [0, 1777, 4096, 8192] {
        let len = BLOCK.min(width - start);
        let piece = block(&ctx, lo + start as i32, 1, len);
        for side in 0..2 {
            assert_eq!(
                piece[side].remaining,
                full[side].remaining[start..start + len]
            );
            for cell in 0..len {
                if piece[side].remaining[cell] == 1 {
                    assert_eq!(piece[side].powers(cell), full[side].powers(start + cell));
                }
            }
        }
    }
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let job = job(curve, 17);
        let ctx = Context::new(&job).unwrap();
        for a in [-1_000_000, -999_999, -1, 0, 1, 999_999, 1_000_000] {
            for b in [1, 999_999, 1_000_000] {
                let input = [a.into(), b.into()];
                let forms = ctx.fields.each_ref().map(|poly| {
                    polynomial::resultant(poly, &input)
                        .unwrap()
                        .to_i128()
                        .unwrap()
                });
                assert_eq!(forms, ctx.forms(a, b));
            }
        }
    }
}
#[test]
fn rejects_forged_denominator_root_factors_and_maps() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let row = rows(&job, &ctx).remove(0);
    let mut bad = row.clone();
    bad.quadratic_denominator_exponent = 0;
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    bad.quartic_two_exponent ^= 1;
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    bad.forms[1] = "1".into();
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    bad.full_maps[0][0] = "0".repeat(1000);
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    let side = usize::from(bad.powers[0].is_empty());
    bad.powers[side][0].root = bad.powers[side][0].prime;
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = job.clone();
    bad.quadratic_denominator.norm = "1".into();
    assert!(Context::new(&bad).is_err());
}
struct Directory(PathBuf);
#[test]
fn shared_disk_manifests_preserve_every_logical_field_and_reject_changed_cached_bases() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        let dir = Directory::new();
        let original = job(curve, 257);
        let base = VerifiedBase::new(original.base().clone()).unwrap();
        let pool = storage::Pool::create(&dir.0, &base).unwrap();
        let base_path = fs::read_dir(dir.0.join("bases"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let base_bytes = fs::read(&base_path).unwrap();
        for mode in 0..2 {
            let mut job = original.clone();
            if mode == 1 {
                job.large_primes = Some(LargePrimePlan {
                    bound: 1_000_000,
                    max_per_side: 2,
                    cofactor_work: 42,
                });
                let (q, r) = job.factor_base.entries(1)[0];
                job.special_q = Some(lattice::Plan::new(1, q.into(), r.into()).unwrap());
                job.method = LATTICE_LARGE_METHOD.into();
                job.cofactor_seed = Some(CofactorSeed::NormV1);
                job.quadratic_root = true;
                job.quadratic_exceptions = Some(exceptional::Version::MaximalOrderAntiV1);
                job.b_min = Some(7);
            }
            let child = dir.0.join("jobs").join(format!("{mode:06}"));
            pool.save_child(&child, &job).unwrap();
            for loaded in [
                storage::load(&child, None).unwrap(),
                storage::load(&child, Some(&pool)).unwrap(),
            ] {
                assert_eq!(
                    serde_json::to_vec(&loaded).unwrap(),
                    serde_json::to_vec(&job).unwrap()
                );
                assert_eq!(loaded.digest().unwrap(), job.digest().unwrap());
                Context::new(&loaded).unwrap();
            }
            let mut changed: serde_json::Value = serde_json::from_slice(&base_bytes).unwrap();
            changed["bound"] = 258.into();
            fs::write(&base_path, serde_json::to_vec(&changed).unwrap()).unwrap();
            assert!(storage::load(&child, None).is_err());
            assert!(storage::load(&child, Some(&pool)).is_err());
            assert!(storage::Pool::open(&dir.0, &base).is_err());
            fs::write(&base_path, &base_bytes).unwrap();
        }
    }
}
#[test]
fn interrupted_shared_base_setup_recovers_and_reference_paths_are_bounded() {
    let dir = Directory::new();
    let job = job("ss-36", 257);
    let base = VerifiedBase::new(job.base().clone()).unwrap();
    storage::Pool::create(&dir.0, &base).unwrap();
    fs::remove_file(dir.0.join("storage.json")).unwrap();
    assert!(storage::Pool::open(&dir.0, &base).is_err());
    let pool = storage::Pool::create(&dir.0, &base).unwrap();
    let child = dir.0.join("jobs/000000");
    pool.save_child(&child, &job).unwrap();
    let path = child.join("manifest.json");
    let raw = fs::read(&path).unwrap();
    for hash in [
        "../outside".to_string(),
        "A".repeat(64),
        "0".repeat(63),
        "0".repeat(64),
    ] {
        let mut value: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        value["manifest"]["factor_base"] = hash.into();
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(storage::load(&child, None).is_err());
        assert!(storage::load(&child, Some(&pool)).is_err());
    }
    fs::write(&path, &raw).unwrap();
    assert!(storage::load_mode(&child, true).is_ok());
    assert!(storage::load_mode(&child, false).is_err());
    fs::write(&path, serde_json::to_vec(&job).unwrap()).unwrap();
    assert!(storage::load_mode(&child, false).is_ok());
    assert!(storage::load_mode(&child, true).is_err());
    fs::write(&path, &raw).unwrap();
    for name in ["abc", "0000000", "004096"] {
        let wrong = dir.0.join("jobs").join(name);
        fs::create_dir_all(&wrong).unwrap();
        fs::write(wrong.join("manifest.json"), &raw).unwrap();
        assert!(storage::load(&wrong, None).is_err());
    }
}
impl Directory {
    fn new() -> Self {
        let mut id = [0; 16];
        getrandom::getrandom(&mut id).unwrap();
        let path = std::env::temp_dir().join(format!("ecdlp-relations-{}", hex::encode(id)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn journal_replays_repairs_only_torn_tail_and_rejects_corruption() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let rows = rows(&job, &ctx);
    let dir = Directory::new();
    let path = dir.0.join("relations.bin");
    let mut log = journal::Log::open(&path, &job, &ctx, true).unwrap();
    assert!(journal::Log::open(&path, &job, &ctx, false).is_err()); // exclusive file lock
    let row = rows[0].clone();
    let to = row.index + 1;
    log.append(to, std::slice::from_ref(&row), 1 << 20).unwrap();
    let len = log.state.bytes;
    drop(log);
    let mut file = OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(&[100, 0, 0, 0, 1, 2, 3]).unwrap();
    drop(file);
    assert!(journal::Log::open(&path, &job, &ctx, false).is_err());
    let log = journal::Log::open(&path, &job, &ctx, true).unwrap();
    assert_eq!(log.state.bytes, len);
    assert_eq!(log.state.cursor, to);
    assert_eq!(log.state.rows, 1);
    drop(log);
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.seek(SeekFrom::Start(len - 1)).unwrap();
    let mut byte = [0];
    file.read_exact(&mut byte).unwrap();
    file.seek(SeekFrom::Start(len - 1)).unwrap();
    file.write_all(&[byte[0] ^ 1]).unwrap();
    drop(file);
    assert!(journal::Log::open(&path, &job, &ctx, true).is_err());
    assert_eq!(fs::metadata(&path).unwrap().len(), len);
}

// Independent integer Hensel lifting (one base-p digit at a time), not the
// collector's root progressions or its norm-factorization verification.
fn lift(poly: &[i128], root: i128, p: i128, exponent: u32) -> (i128, i128) {
    let mut root = root;
    let mut modulus = p;
    for _ in 1..exponent {
        let next = modulus * p;
        root = (0..p)
            .map(|digit| root + digit * modulus)
            .find(|&r| {
                poly.iter()
                    .rev()
                    .fold(0, |acc, &c| (acc * r + c).rem_euclid(next))
                    == 0
            })
            .unwrap();
        modulus = next;
    }
    (root, modulus)
}
fn valuation(mut n: i128, p: i128, cap: u32) -> u32 {
    for e in 0..cap {
        if n % p != 0 {
            return e;
        }
        n /= p;
    }
    cap
}
#[test]
fn local_valuations_prove_ordinary_roots_denominator_and_ramified_two() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let found = rows(&job, &ctx);
    let small = ctx.model.small.unwrap();
    let mut leading = small.v;
    let mut leading_primes = Vec::new();
    for p in super::super::factor_base::primes(10000).unwrap() {
        if leading % i128::from(p) == 0 {
            let e = valuation(leading, i128::from(p), 32);
            leading /= i128::from(p).pow(e);
            leading_primes.push((i128::from(p), e));
        }
    }
    assert_eq!(leading, 1);
    for row in &found {
        let (a, b) = (i128::from(row.a), i128::from(row.b));
        for (side, powers) in row.powers.iter().enumerate() {
            let poly: Vec<_> = ctx.fields[side]
                .iter()
                .map(|x| x.to_i128().unwrap())
                .collect();
            for power in powers {
                let p = i128::from(power.prime);
                let e = power.exponent;
                // The fixture's largest repeated prime is small enough for this exhaustive digit lift.
                let (root, _) = lift(&poly, i128::from(power.root), p, e + 1);
                assert_eq!(valuation(a + b * root, p, e + 1), e);
            }
        }
        for &(p, e) in &leading_primes {
            let poly = [small.c * small.v * small.v, small.u, 1];
            let (finite, _) = lift(&poly, 0, p, e + 1);
            let (pole, _) = lift(&poly, (-small.u).rem_euclid(p), p, e + 1);
            // (a*v+b*theta)/(v) has valuation zero at the finite branch
            // and -e at the pole; J=(v,theta+u) has precisely (0,e).
            assert_eq!(valuation(a * small.v + b * finite, p, e + 1), e);
            assert_eq!(valuation(a * small.v + b * pole, p, e + 1), 0);
            assert_eq!(valuation(finite + small.u, p, e + 1).min(e), 0);
            assert_eq!(valuation(pole + small.u, p, e + 1).min(e), e);
        }
        assert_eq!(
            valuation(a.pow(4) + b.pow(4), 2, 4),
            row.quartic_two_exponent
        );
    }
    assert_eq!(
        polynomial::resultant(&ctx.fields[0], &[1.into(), (-1).into()]).unwrap(),
        2.into()
    );
    // Independently expand Phi8(1-T) and check Eisenstein at two.
    let mut translated = vec![BigInt::zero(); 5];
    let mut power = vec![BigInt::one()];
    for coefficient in &ctx.fields[0] {
        for (i, x) in power.iter().enumerate() {
            translated[i] += coefficient * x;
        }
        let mut next = vec![BigInt::zero(); power.len() + 1];
        for (i, x) in power.iter().enumerate() {
            next[i] += x;
            next[i + 1] -= x;
        }
        power = next;
    }
    assert_eq!(translated, [2, -4, 6, -4, 1].map(BigInt::from));
    assert!(translated[..4].iter().all(|x| x % 2u32 == BigInt::zero()));
    assert_ne!(&translated[0] % 4u32, BigInt::zero());
}
#[test]
fn journal_limits_partial_header_manifest_binding_and_mathematical_checks() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let rows = rows(&job, &ctx);
    let dir = Directory::new();
    let path = dir.0.join("relations.bin");
    fs::write(&path, b"ECDR").unwrap();
    assert!(journal::Log::open(&path, &job, &ctx, false).is_err());
    let mut log = journal::Log::open(&path, &job, &ctx, true).unwrap();
    assert!(log.append(job.total(), &rows[..1], 40).is_err());
    assert_eq!(log.state.bytes, 40);
    let mut bad = rows[0].clone();
    bad.forms[0] = "7".into();
    log.append(bad.index + 1, &[bad], 1 << 20).unwrap();
    drop(log);
    assert!(journal::Log::open(&path, &job, &ctx, true).is_err()); // valid checksum is not a proof
    let mut different = job.clone();
    different.b_max += 1;
    assert!(journal::Log::open(&path, &different, &ctx, false).is_err());
}
