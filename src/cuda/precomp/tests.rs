use super::*;

extern "C" {
    fn host_precomp_target(
        seeds: *const u32,
        states: *mut u32,
        params: *const Params,
        q: *const Walk,
        threads: u32,
    );
    fn host_precomp_walk(
        build: u32,
        states: *mut u32,
        prefix: *mut u32,
        table: *const Walk,
        params: *const Params,
        keys: *mut u32,
        values: *mut U,
        mask: u32,
        count: *mut u32,
        goal: u32,
        error: *mut u32,
        answer: *mut u32,
        threads: u32,
        iterations: u32,
        dp_mask: u32,
    );
}

#[test]
fn dimensions_and_supported_curves_are_bounded() {
    for id in [
        CurveId::Ecdlp36,
        CurveId::Ss36,
        CurveId::Ecdlp52,
        CurveId::Ss52,
        CurveId::Ecdlp64,
        CurveId::Ecdlp80,
        CurveId::Ss68,
    ] {
        assert!(supported(id));
        let (goal, slots, dp) = limits(id, None, None).unwrap();
        assert_eq!(slots, 2 * goal);
        assert!((1..=24).contains(&dp));
    }
    assert!(!supported(CurveId::Ecdlp96));
    assert!(limits(CurveId::Ecdlp80, Some(29), Some(12)).is_ok());
    assert!(limits(CurveId::Ecdlp36, Some(29), Some(24)).is_err());
    assert_eq!(fingerprint(u64::MAX), u32::MAX - 1);
}

#[test]
fn every_matching_fingerprint_in_a_wrapping_probe_chain_is_verified() {
    let r = Reference::new(CurveId::Ecdlp64).unwrap();
    let secret = 12345u64;
    let target = r.group.scale(&r.group.generator(), &BigUint::from(secret));
    let online = 19u64;
    let hash = u64::MAX;
    let key = fingerprint(hash);
    let pair = Candidate {
        pre: limbs(&BigUint::from(1u32)),
        online: limbs(&BigUint::from(online)),
        hash,
        slot: 15,
    };
    let genuine = online + secret;
    let found = recover_chain(&r, &target, pair, 15, |slot| match slot {
        0 => Ok((key, limbs(&BigUint::from(genuine)))),
        1 => Ok((u32::MAX, U::default())),
        _ => panic!("unexpected probe slot {slot}"),
    })
    .unwrap();
    assert_eq!(found, Some(BigUint::from(secret)));
    assert_eq!(
        recover_chain(
            &r,
            &target,
            Candidate {
                pre: limbs(&BigUint::from(genuine)),
                ..pair
            },
            15,
            |_| { panic!("genuine first row must avoid probing") }
        )
        .unwrap(),
        found
    );
    assert!(
        recover_chain(&r, &target, Candidate { slot: 16, ..pair }, 15, |_| {
            panic!("out-of-range slot must not be read")
        })
        .is_err()
    );
    assert!(recover_chain(
        &r,
        &target,
        Candidate {
            online: limbs(&r.c.n),
            ..pair
        },
        15,
        |_| { panic!("out-of-range coefficient must not be used") }
    )
    .is_err());
    assert_eq!(
        recover_chain(&r, &target, pair, 15, |_| Ok((u32::MAX, U::default()))).unwrap(),
        None
    );
    assert!(recover_chain(&r, &target, pair, 15, |_| Ok((
        key,
        limbs(&BigUint::from(1u32))
    )))
    .is_err());
}

#[test]
fn wide_precomputed_coefficients_recover_the_original_curve_scalar() {
    let r = Reference::new(CurveId::Ecdlp80).unwrap();
    let secret = (BigUint::one() << 70) + BigUint::from(12345u32);
    let online = (BigUint::one() << 69) + BigUint::from(19u32);
    let pre = (&secret + &online) % &r.c.n;
    let target = r.group.scale(&r.group.generator(), &secret);
    let candidate = Candidate {
        pre: limbs(&pre),
        online: limbs(&online),
        hash: 42,
        slot: 0,
    };
    assert_eq!(
        recover_chain(&r, &target, candidate, 15, |_| {
            panic!("genuine first row must avoid probing")
        })
        .unwrap(),
        Some(secret.clone())
    );
    let words = [
        candidate.pre.0[0],
        candidate.pre.0[1],
        candidate.pre.0[2],
        candidate.online.0[0],
        candidate.online.0[1],
        candidate.online.0[2],
        42,
        0,
        0,
    ];
    assert_eq!(Candidate::from_words(words).pre, candidate.pre);
    assert_eq!(Candidate::from_words(words).online, candidate.online);

    let wrapping_online = &r.c.n - BigUint::from(17u32);
    let wrapping_pre = (&wrapping_online + &secret) % &r.c.n;
    assert!(wrapping_pre < wrapping_online);
    assert_eq!(
        recover(&r, &target, limbs(&wrapping_pre), limbs(&wrapping_online)).unwrap(),
        Some(secret)
    );
}

fn run_host_case(id: CurveId, goal: u32, dp_mask: u32, solve_targets: bool) {
    const THREADS: usize = 128;
    let slots = (goal * 2) as usize;
    let r = Reference::new(id).unwrap();
    let identity = r.group.scale(&r.group.generator(), &BigUint::zero());
    let seeds = soa(
        &r.states(&identity, SEED ^ 0x4090, THREADS * BATCH),
        THREADS,
    );
    let mut states = seeds.clone();
    let table = jumps(&r);
    let mut prefix = vec![0u32; THREADS * BATCH * 3];
    let mut keys = vec![u32::MAX; slots];
    let mut values = vec![U::default(); slots];
    let mut count = 0;
    let mut error = 0;
    let mut answer = [0u32; 9];
    for _ in 0..1024 {
        // SAFETY: host emulation uses the production CUDA body; all buffers
        // match its fixed ABI, SoA layout, 128 lanes and 8192 hash slots.
        unsafe {
            host_precomp_walk(
                1,
                states.as_mut_ptr(),
                prefix.as_mut_ptr(),
                table.as_ptr(),
                &r.params,
                keys.as_mut_ptr(),
                values.as_mut_ptr(),
                (slots - 1) as u32,
                &mut count,
                goal,
                &mut error,
                answer.as_mut_ptr(),
                THREADS as u32,
                16,
                dp_mask,
            );
        }
        assert_eq!(error, 0, "{} build failure", id.as_str());
        if count >= goal {
            break;
        }
    }
    assert!(count >= goal, "{} did not build", id.as_str());
    assert_eq!(
        keys.iter().filter(|&&key| key != u32::MAX).count(),
        goal as usize
    );
    for (&key, &a) in keys
        .iter()
        .zip(&values)
        .filter(|(key, _)| **key != u32::MAX)
        .take(32)
    {
        let scalar = integer(a);
        assert!(scalar < r.c.n);
        let point = r.group.scale(&r.group.generator(), &scalar);
        let encoded = r.encode(point, scalar, BigUint::zero());
        assert_eq!(encoded.x.0[0] & dp_mask, 0);
        assert_eq!(fingerprint(point_hash(encoded)), key);
    }
    if !solve_targets {
        return;
    }
    let frozen_keys = keys.clone();
    let frozen_values = values.clone();
    for secret in [1u64, 1234567, 7] {
        let target = r.group.scale(&r.group.generator(), &BigUint::from(secret));
        let q = r.encode(target.clone(), BigUint::zero(), BigUint::zero());
        states.fill(0);
        // SAFETY: immutable seeds and writable states use identical SoA sizes.
        unsafe {
            host_precomp_target(
                seeds.as_ptr(),
                states.as_mut_ptr(),
                &r.params,
                &q,
                THREADS as u32,
            )
        };
        count = 0;
        error = 0;
        let mut solved = None;
        for _ in 0..4096 {
            // SAFETY: same buffers and kernel ABI as the build invocation.
            unsafe {
                host_precomp_walk(
                    0,
                    states.as_mut_ptr(),
                    prefix.as_mut_ptr(),
                    table.as_ptr(),
                    &r.params,
                    keys.as_mut_ptr(),
                    values.as_mut_ptr(),
                    (slots - 1) as u32,
                    &mut count,
                    goal,
                    &mut error,
                    answer.as_mut_ptr(),
                    THREADS as u32,
                    16,
                    dp_mask,
                );
            }
            assert_eq!(error, 0);
            if count == 1 {
                solved = recover_chain(
                    &r,
                    &target,
                    Candidate::from_words(answer),
                    (slots - 1) as u32,
                    |slot| Ok((keys[slot], values[slot])),
                )
                .unwrap();
                if solved.is_some() {
                    break;
                }
                count = 0;
            }
        }
        assert_eq!(
            solved,
            Some(BigUint::from(secret)),
            "{} secret {secret}",
            id.as_str()
        );
        assert_eq!(keys, frozen_keys);
        assert_eq!(values, frozen_values);
    }
}

#[test]
fn exact_precomputed_kernel_builds_and_solves_multiple_targets() {
    for id in [CurveId::Ecdlp36, CurveId::Ss36] {
        run_host_case(id, 4096, 127, true);
    }
    // The 60-bit SS-68 order needs a full-scale table to recover a random
    // target, but a bounded build checks the wider-field kernel and CPU hash.
    run_host_case(CurveId::Ss68, 512, 31, false);
    run_host_case(CurveId::Ecdlp80, 512, 31, false);
}
