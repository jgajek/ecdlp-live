use super::*;

#[test]
fn rectangular_physical_ends_match_exhaustive_signed_coordinates() {
    for q in (3..54).filter(|&q| cofactor::prime64_reference(&q.into())) {
        for r in 1..q {
            let ideal = lattice::Plan::new(0, q, r).unwrap();
            for radius in [1, 3] {
                for first in [1, 3] {
                    for bound in [1, 4, 16, 64] {
                        let expected = (first..=9).rfind(|&last| {
                            (first..=last).all(|j| {
                                (-(radius as i32)..=radius as i32).all(|i| {
                                    let (a, b) = ideal.pair(i, j);
                                    a.unsigned_abs() <= bound && b <= bound
                                })
                            })
                        });
                        assert_eq!(
                            ideal.fit_b_max(radius, first, 9, bound).unwrap(),
                            expected,
                            "q={q} r={r} R={radius} first={first} H={bound}"
                        );
                    }
                }
            }
        }
    }
    let ideal = lattice::Plan::new(0, 17, 2).unwrap();
    for (radius, first, last, bound) in [
        (0, 1, 9, 64),
        (1_000_001, 1, 9, 64),
        (1, 0, 9, 64),
        (1, 10, 9, 64),
        (1, 1, 1_000_001, 64),
        (1, 1, 9, 0),
        (1, 1, 9, 1_000_001),
    ] {
        assert!(ideal.fit_b_max(radius, first, last, bound).is_err());
    }
}

#[test]
fn fitted_jobs_validate_all_widths_and_reject_noncanonical_plans() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        for shaped in [false, true] {
            let mut template = crate::sieve::relations::tests::job(curve, 1000);
            template.quadratic_root = shaped;
            template.radius = 2;
            template.b_max = 1000;
            template.b_min = Some(2);
            let base = VerifiedBase::new(template.base().clone()).unwrap();
            let ctx = template_context(&base, &template, true).unwrap();
            let ideals = generate::select_where(&template, 1, 3, 500, 16, false, |ideal| {
                Ok(fit_end(&template, ideal, &ctx.model, 64)?.is_some())
            })
            .unwrap();
            let ends: Vec<_> = ideals
                .iter()
                .map(|ideal| fit_end(&template, ideal, &ctx.model, 64).unwrap().unwrap())
                .collect();
            assert!(ends.iter().any(|&end| end < template.b_max));
            let original = Plan {
                schema: PHYSICAL_SCHEMA.into(),
                template,
                ideals,
                row_bands: None,
                q_b_max: Some(ends),
                physical_bound: Some(64),
                share_base: false,
            };
            original.verify().unwrap();
            for i in 0..original.len() {
                let job = original.job(i);
                let ctx = base.context(&job).unwrap();
                for index in 0..job.total() {
                    let (a, b) = ctx.pair(&job, index);
                    assert!(a.unsigned_abs() <= 64 && b <= 64, "{curve} root={shaped}");
                }
            }
            for kind in 0..9 {
                let mut changed: Plan =
                    serde_json::from_value(serde_json::to_value(&original).unwrap()).unwrap();
                match kind {
                    0 => changed.q_b_max.as_mut().unwrap()[0] -= 1,
                    1 => changed.q_b_max.as_mut().unwrap()[0] += 1,
                    2 => {
                        changed.q_b_max.as_mut().unwrap().pop();
                    }
                    3 => changed.q_b_max = None,
                    4 => changed.physical_bound = None,
                    5 => changed.physical_bound = Some(0),
                    6 => changed.physical_bound = Some(1_000_001),
                    7 => changed.schema = ADAPTIVE_SCHEMA.into(),
                    _ => changed.row_bands = Some(vec![[2, 3]]),
                }
                assert!(
                    changed.verify().is_err(),
                    "{curve} root={shaped} mutation={kind}"
                );
            }
        }
    }
}

#[test]
fn physical_admission_precedes_job_cap_and_preserves_frobenius_coverage() {
    let mut template = crate::sieve::relations::tests::job("ss-128", 1000);
    template.radius = 3;
    template.b_max = 128;
    let ctx = Context::new(&template).unwrap();
    let all = generate::select(&template, 1, 3, 1000, 4096, false).unwrap();
    let mut suppressed = 0;
    for ideal in &all {
        if !orbits::keep(ideal).unwrap() {
            suppressed += 1;
            let r = ideal.prime - power_mod(ideal.root, ideal.prime - 2, ideal.prime);
            let other = lattice::Plan::new(1, ideal.prime, r).unwrap();
            for bound in [10, 100, 1000] {
                assert_eq!(
                    fit_end(&template, ideal, &ctx.model, bound).unwrap(),
                    fit_end(&template, &other, &ctx.model, bound).unwrap()
                );
            }
        }
    }
    assert!(suppressed > 10);
    // Start at an excluded ideal which is followed by at least two admissible
    // jobs, so applying the cap before fitting cannot accidentally pass.
    for shaped in [false, true] {
        template.quadratic_root = shaped;
        let lo = all
            .iter()
            .find(|ideal| {
                fit_end(&template, ideal, &ctx.model, 32).unwrap().is_none()
                    && all
                        .iter()
                        .filter(|next| {
                            next.prime > ideal.prime
                                && fit_end(&template, next, &ctx.model, 32).unwrap().is_some()
                        })
                        .count()
                        >= 2
            })
            .unwrap()
            .prime;
        for frobenius in [false, true].into_iter().filter(|&f| !shaped || !f) {
            let expected: Vec<_> = all
                .iter()
                .filter(|ideal| {
                    ideal.prime >= lo
                        && (!frobenius || orbits::keep(ideal).unwrap())
                        && fit_end(&template, ideal, &ctx.model, 32).unwrap().is_some()
                })
                .take(2)
                .map(|ideal| (ideal.prime, ideal.root))
                .collect();
            assert_eq!(expected.len(), 2);
            let actual = generate::select_where(&template, 1, lo, 1000, 2, frobenius, |ideal| {
                Ok(fit_end(&template, ideal, &ctx.model, 32)?.is_some())
            })
            .unwrap();
            assert_eq!(
                actual
                    .iter()
                    .map(|ideal| (ideal.prime, ideal.root))
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }
}
