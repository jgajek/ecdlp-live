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
        values: *mut u64,
        mask: u32,
        count: *mut u32,
        goal: u32,
        error: *mut u32,
        answer: *mut u64,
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
        CurveId::Ss68,
    ] {
        assert!(supported(id));
        let (goal, slots, dp) = limits(id, None, None).unwrap();
        assert_eq!(slots, 2 * goal);
        assert!((1..=24).contains(&dp));
    }
    assert!(!supported(CurveId::Ecdlp80));
    assert!(limits(CurveId::Ecdlp80, Some(8), Some(1)).is_err());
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
    let pair = [1, online, hash, 15];
    let genuine = online + secret;
    let found = recover_chain(&r, &target, pair, 15, |slot| match slot {
        0 => Ok((key, genuine)),
        1 => Ok((u32::MAX, 0)),
        _ => panic!("unexpected probe slot {slot}"),
    })
    .unwrap();
    assert_eq!(found, Some(BigUint::from(secret)));
    assert_eq!(
        recover_chain(&r, &target, [genuine, online, hash, 15], 15, |_| {
            panic!("genuine first row must avoid probing")
        })
        .unwrap(),
        found
    );
    assert!(recover_chain(&r, &target, [1, online, hash, 16], 15, |_| {
        panic!("out-of-range slot must not be read")
    })
    .is_err());
    assert!(recover_chain(
        &r,
        &target,
        [1, r.c.n.to_u64().unwrap(), hash, 15],
        15,
        |_| { panic!("out-of-range coefficient must not be used") }
    )
    .is_err());
    assert_eq!(
        recover_chain(&r, &target, pair, 15, |_| Ok((u32::MAX, 0))).unwrap(),
        None
    );
    assert!(recover_chain(&r, &target, pair, 15, |_| Ok((key, 1))).is_err());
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
    let mut values = vec![0u64; slots];
    let mut count = 0;
    let mut error = 0;
    let mut answer = [0u64; 4];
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
        let scalar = BigUint::from(a);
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
                solved = recover_chain(&r, &target, answer, (slots - 1) as u32, |slot| {
                    Ok((keys[slot], values[slot]))
                })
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
}
