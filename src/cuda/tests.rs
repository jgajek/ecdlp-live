use super::*;

#[test]
fn dense_small_curve_output_keeps_headroom_without_changing_launch_cadence() {
    assert_eq!(search_output_capacity(131_072, 4), 262_144);
    assert_eq!(search_output_capacity(32_768, 4), CAPACITY);
    for threads in [128, 32_768, 131_072] {
        for dp_bits in 1..=30 {
            let walks = threads as usize * BATCH;
            let expected = walks.div_ceil(1usize << dp_bits);
            let capacity = search_output_capacity(threads, dp_bits);
            assert!(capacity >= CAPACITY);
            assert!(capacity <= CAPACITY.max(walks));
            if expected * 4 <= walks {
                assert!(capacity >= expected * 4);
            }
        }
    }
}

extern "C" {
    fn host_l2_walk(
        states: *mut u32,
        prefix: *mut u32,
        table: *const Walk,
        params: *const Params,
        output: *mut Walk,
        count: *mut u32,
        overflow: *mut u32,
        capacity: u32,
        threads: u32,
        iterations: u32,
        mask: u32,
    );
    fn host_l2_walk_negation_orbit(
        states: *mut u32,
        prefix: *mut u32,
        phases: *mut u32,
        table: *const Walk,
        params: *const Params,
        output: *mut Walk,
        output_phases: *mut u32,
        count: *mut u32,
        overflow: *mut u32,
        capacity: u32,
        threads: u32,
        iterations: u32,
        mask: u32,
    );
    fn host_rho_sequence(
        states: *mut u32,
        params: *const Params,
        origin: *const Walk,
        generator: *const Walk,
        threads: u32,
    );
    fn host_arithmetic(a: *const U, b: *const U, out: *mut U, params: *const Params, n: u32);
    fn host_batch(w: *mut Walk, table: *const Walk, params: *const Params);
    fn host_walk(
        states: *mut u32,
        table: *const Walk,
        params: *const Params,
        output: *mut Walk,
        count: *mut u32,
        overflow: *mut u32,
        capacity: u32,
        threads: u32,
        iterations: u32,
        mask: u32,
    );
}
fn batch(r: &Reference, w: &mut [Walk], table: &[Walk]) {
    assert_eq!(w.len(), BATCH);
    assert_eq!(table.len(), 64);
    // SAFETY: fixed-size repr(C) buffers match the shared C++ kernel ABI.
    unsafe { host_batch(w.as_mut_ptr(), table.as_ptr(), &r.params) }
}
#[test]
fn layouts_match_cuda_abi() {
    assert_eq!(std::mem::size_of::<U>(), 12);
    assert_eq!(std::mem::size_of::<Walk>(), 48);
    assert_eq!(std::mem::size_of::<Params>(), 64);
    assert_eq!(std::mem::align_of::<Walk>(), 4);
}
#[test]
fn gpu_initial_sequence_matches_all_curves_and_exceptional_origins() {
    for id in CURVES {
        let r = Reference::new(id).unwrap();
        let generator = r.encode(r.group.generator(), BigUint::zero(), BigUint::zero());
        let target = r.group.scale(&r.group.generator(), &BigUint::from(1234u32));
        let n = &r.c.n;
        let cases = [
            (BigUint::zero(), BigUint::zero()),
            (BigUint::one(), BigUint::zero()),
            (n - 1u32, BigUint::zero()),
            (n - 1u32, n - 1u32),
            (n - 13u32, BigUint::from(7u32)),
        ];
        for (a, b) in cases {
            let origin = r.encode(
                r.group.plus(
                    &r.group.scale(&r.group.generator(), &a),
                    &r.group.scale(&target, &b),
                ),
                a.clone(),
                b.clone(),
            );
            // Non-block-multiple launch dimensions exercise indexing guards;
            // the near-order origins force scalar wrap and inverse-to-identity.
            let threads = 3;
            let mut actual = vec![0u32; threads * BATCH * 12];
            let expected: Vec<_> = (0..threads * BATCH)
                .map(|i| {
                    let next_a = (&a + i) % n;
                    r.encode(
                        r.group.plus(
                            &r.group.scale(&r.group.generator(), &next_a),
                            &r.group.scale(&target, &b),
                        ),
                        next_a,
                        b.clone(),
                    )
                })
                .collect();
            // SAFETY: the host emulator runs the exact production entry point
            // over initialized, correctly sized SoA and repr(C) input buffers.
            unsafe {
                host_rho_sequence(
                    actual.as_mut_ptr(),
                    &r.params,
                    &origin,
                    &generator,
                    threads as u32,
                );
            }
            assert_eq!(
                actual,
                soa(&expected, threads),
                "{} a={a} b={b}",
                id.as_str()
            );
        }
    }
}
#[test]
fn prewarm_rejects_invalid_device_selections_before_loading_cuda() {
    assert!(prewarm(&[]).is_err());
    assert!(prewarm(&[0, 0]).is_err());
    assert!(prewarm(&(0..17).collect::<Vec<_>>()).is_err());
}
#[test]
fn shared_device_arithmetic_matches_big_integers_all_supported_curves() {
    for id in CURVES {
        let r = Reference::new(id).unwrap();
        let (a, b, expected) = arithmetic_vectors(&r, 2048);
        let mut out = vec![U::default(); expected.len()];
        // SAFETY: matching arrays of n inputs and 4*n output records.
        unsafe {
            host_arithmetic(
                a.as_ptr(),
                b.as_ptr(),
                out.as_mut_ptr(),
                &r.params,
                a.len() as u32,
            )
        }
        assert_eq!(out, expected, "{}", id.as_str());
    }
}
#[test]
fn p96_arithmetic_and_l2_match_independent_reference() {
    let r = Reference::new(CurveId::Ecdlp96).unwrap();
    let (a, b, expected) = arithmetic_vectors(&r, 8_192);
    let mut out = vec![U::default(); expected.len()];
    // SAFETY: matching initialized arrays and exact repr(C) parameters.
    unsafe {
        host_arithmetic(
            a.as_ptr(),
            b.as_ptr(),
            out.as_mut_ptr(),
            &r.params,
            a.len() as u32,
        )
    }
    assert_eq!(out, expected);
    check_production_variant(CurveId::Ecdlp96, true, false);
}
#[test]
fn p96_negation_orbit_kernel_preserves_independent_group_relation() {
    const THREADS: usize = 16;
    const ITERATIONS: usize = 4;
    let r = Reference::new(CurveId::Ecdlp96).unwrap();
    let target = r
        .group
        .scale(&r.group.generator(), &BigUint::from(1_234_567u32));
    let orbit = CubicOrbit::new_negation(&r);
    let mut states = r.states(&target, 44, THREADS * BATCH);
    let mut phases = Vec::with_capacity(states.len());
    for state in &mut states {
        let (canonical, phase) = orbit.canonical_position(&r, *state);
        *state = canonical;
        phases.push(CubicOrbit::tag(canonical, phase));
    }
    let table = orbit.phase_table(&r, &r.table(&target, 45)).unwrap();
    let mut device_states = soa(&states, THREADS);
    let mut prefix = vec![0u32; THREADS * BATCH * 3];
    let mut output = vec![Walk::default(); THREADS * BATCH * ITERATIONS];
    let mut output_phases = vec![0u32; output.len()];
    let mut count = 0u32;
    let mut overflow = 0u32;
    // SAFETY: all buffers are sized for THREADS*BATCH walks and ITERATIONS outputs.
    unsafe {
        host_l2_walk_negation_orbit(
            device_states.as_mut_ptr(),
            prefix.as_mut_ptr(),
            phases.as_mut_ptr(),
            table.as_ptr(),
            &r.params,
            output.as_mut_ptr(),
            output_phases.as_mut_ptr(),
            &mut count,
            &mut overflow,
            output.len() as u32,
            THREADS as u32,
            ITERATIONS as u32,
            0,
        );
    }
    assert_eq!(overflow, 0);
    assert!(count > 0);
    for (state, phase) in output[..count as usize]
        .iter()
        .zip(&output_phases[..count as usize])
    {
        assert!(*phase < 2);
        let normalized = orbit.normalize(&r, *state, *phase);
        assert_eq!(r.point(normalized), r.expected(normalized, &target));
    }
    for (index, tag) in phases.iter().enumerate() {
        let batch = index / THREADS;
        let thread = index % THREADS;
        let field = |k: usize| {
            U(std::array::from_fn(|j| {
                device_states[(batch * 12 + k * 3 + j) * THREADS + thread]
            }))
        };
        let state = Walk {
            x: field(0),
            y: field(1),
            a: field(2),
            b: field(3),
        };
        let normalized = orbit.normalize(&r, state, tag & 1);
        assert_eq!(r.point(normalized), r.expected(normalized, &target));
    }
}
#[test]
fn shared_device_batch_matches_reference_including_exceptional_points() {
    for id in CURVES {
        let r = Reference::new(id).unwrap();
        let target = r
            .group
            .scale(&r.group.generator(), &BigUint::from(1234567u32));
        let (mut states, table, expected) = batch_vectors(&r, &target);
        batch(&r, &mut states, &table);
        assert_eq!(states, expected, "{}", id.as_str());
        let table = r.table(&target, 123);
        for _ in 0..64 {
            batch(&r, &mut states, &table);
        }
        for s in states {
            assert_eq!(r.point(s), r.expected(s, &target), "{}", id.as_str());
        }
    }
}
#[test]
fn collision_recovery_checks_the_target() {
    for id in CURVES {
        let r = Reference::new(id).unwrap();
        let secret = BigUint::from(1234567u32);
        let q = r.group.scale(&r.group.generator(), &secret);
        let left = r.encode(q.clone(), secret.clone(), BigUint::zero());
        let right = r.encode(q.clone(), BigUint::zero(), BigUint::one());
        assert_eq!(r.recover(&q, left, right), Some(secret));
        assert_eq!(r.recover(&q, left, left), None);
        let wrong = r.group.plus(&q, &r.group.generator());
        assert_eq!(r.recover(&wrong, left, right), None);
    }
}
#[test]
fn state_layout_is_coalesced_and_lossless() {
    let states: Vec<_> = (0..BATCH * 128)
        .map(|i| Walk {
            x: U([i as u32, 1, 2]),
            y: U([3, 4, 5]),
            a: U([6, 7, 8]),
            b: U([9, 10, 11]),
        })
        .collect();
    let words = soa(&states, 128);
    for (i, w) in states.iter().enumerate() {
        let original = [w.x.0, w.y.0, w.a.0, w.b.0].concat();
        for j in 0..12 {
            assert_eq!(words[((i / 128) * 12 + j) * 128 + i % 128], original[j]);
        }
    }
}
#[test]
fn production_kernel_state_output_and_overflow_match_reference() {
    for id in [CurveId::Ecdlp80, CurveId::Bn96] {
        check_production_kernel(id);
    }
}
fn check_production_kernel(id: CurveId) {
    check_production_variant(id, false, false);
}
#[test]
fn l2_production_kernel_matches_all_curves_exceptional_points_and_output_guards() {
    for id in CURVES {
        for exceptional in [false, true] {
            check_production_variant(id, true, exceptional);
        }
    }
}
fn check_production_variant(id: CurveId, l2: bool, exceptional: bool) {
    let r = Reference::new(id).unwrap();
    let target = r
        .group
        .scale(&r.group.generator(), &BigUint::from(1234567u32));
    let mut states = r.states(&target, 44, 128 * BATCH);
    let mut table = r.table(&target, 45);
    if exceptional {
        let (special, jumps, _) = batch_vectors(&r, &target);
        for (i, state) in states.iter_mut().enumerate() {
            *state = special[i % BATCH];
        }
        table = jumps;
    }
    let input = soa(&states, 128);
    let mut expected = Vec::new();
    for _ in 0..2 {
        for w in &mut states {
            let t = table[selector(*w)];
            *w = r.encode(
                r.group.plus(&r.point(*w), &r.point(t)),
                (integer(w.a) + integer(t.a)) % &r.c.n,
                (integer(w.b) + integer(t.b)) % &r.c.n,
            );
            if w.x != U::default() || w.y != U::default() {
                expected.push(*w);
            }
        }
    }
    expected.sort_unstable();
    for capacity in [2048usize, 8] {
        let mut device_states = input.clone();
        let guard = Walk {
            x: U([123, 456, 789]),
            ..Walk::default()
        };
        let mut output = vec![guard; capacity + 1];
        let mut count = 0u32;
        let mut overflow = 0u32;
        let mut prefix = vec![0u32; 128 * BATCH * 3];
        // SAFETY: host launch emulator executes sequentially on buffers sized
        // for 128*8 states and capacity records, followed by an untouched guard.
        unsafe {
            if l2 {
                host_l2_walk(
                    device_states.as_mut_ptr(),
                    prefix.as_mut_ptr(),
                    table.as_ptr(),
                    &r.params,
                    output.as_mut_ptr(),
                    &mut count,
                    &mut overflow,
                    capacity as u32,
                    128,
                    2,
                    0,
                );
            } else {
                host_walk(
                    device_states.as_mut_ptr(),
                    table.as_ptr(),
                    &r.params,
                    output.as_mut_ptr(),
                    &mut count,
                    &mut overflow,
                    capacity as u32,
                    128,
                    2,
                    0,
                );
            }
        }
        assert_eq!(device_states, soa(&states, 128));
        assert_eq!(count as usize, expected.len());
        assert_eq!(output[capacity], guard);
        if capacity == 2048 {
            assert_eq!(overflow, 0);
            output.truncate(count as usize);
            output.sort_unstable();
            assert_eq!(output, expected);
        } else {
            assert_eq!(overflow, 1);
        }
    }
}
#[test]
fn checkpoint_round_trip_binding_corruption_and_storage_limit() {
    for id in [CurveId::Ecdlp36, CurveId::Bn96] {
        check_checkpoint(id);
    }
}

#[test]
fn failed_periodic_checkpoint_retries_resets_and_preserves_final_snapshot() {
    let id = CurveId::Ecdlp36;
    let r = Reference::new(id).unwrap();
    let target = r
        .group
        .scale(&r.group.generator(), &BigUint::from(1234567u32));
    let w = r
        .states(&target, 42, 100)
        .into_iter()
        .find(|w| w.x.0[0] & 1 == 0)
        .unwrap();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "ecdlp-cuda-checkpoint-write-failure-{}-{nonce}.json",
        std::process::id()
    ));
    let snapshot = || Snapshot {
        schema: SCHEMA.into(),
        curve: id.as_str().into(),
        target: hex::encode(r.group.key(&target)),
        seed: 42,
        dp_bits: 1,
        ops: 1234,
        compute_ms: 56,
        entries: vec![w],
    };
    let options = Options {
        device: 0,
        gpu_threads: 128,
        legacy_kernel: false,
        cubic_orbit: false,
        negation_orbit: false,
        walk_nonce: None,
        dp_bits: 1,
        seed: 42,
        seconds: 1,
        max_points: 10,
        checkpoint: None,
    };
    let mut failures = CheckpointFailures::default();

    // A destination directory forces the same atomic rename to fail on both
    // Windows and Unix, without relying on permissions or a GPU device.
    fs::create_dir(&path).unwrap();
    for expected in 1..=2 {
        assert!(!failures.finish(start_checkpoint(&path, snapshot())));
        assert_eq!(failures.consecutive, expected);
    }
    fs::remove_dir(&path).unwrap();
    assert!(!failures.finish(start_checkpoint(&path, snapshot())));
    assert_eq!(failures.consecutive, 0);
    assert!(load(&path, id, &r, &target, &options, None).is_ok());

    // A second failure before replacing a published checkpoint leaves that
    // older checkpoint intact. Unblock the sidecar and verify the reset again.
    let sidecar = crate::runtime::sidecar(&path, ".cuda.tmp");
    fs::create_dir(&sidecar).unwrap();
    assert!(!failures.finish(start_checkpoint(&path, snapshot())));
    assert_eq!(failures.consecutive, 1);
    assert!(load(&path, id, &r, &target, &options, None).is_ok());
    fs::remove_dir(&sidecar).unwrap();
    assert!(!failures.finish(start_checkpoint(&path, snapshot())));
    assert_eq!(failures.consecutive, 0);

    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    for expected in 1..=MAX_CHECKPOINT_FAILURES {
        assert_eq!(
            failures.finish(start_checkpoint(&path, snapshot())),
            expected == MAX_CHECKPOINT_FAILURES
        );
        assert_eq!(failures.consecutive, expected);
    }
    // The search's final synchronous save can recover after the third failed
    // periodic write, and the resulting snapshot remains resumable.
    fs::remove_dir(&path).unwrap();
    save(&path, snapshot()).unwrap();
    let (points, ops, ms) = load(&path, id, &r, &target, &options, None).unwrap();
    assert_eq!(points[&(w.x, w.y)], w);
    assert_eq!((ops, ms), (1234, 56));
    fs::remove_file(path).unwrap();
}
#[cfg(windows)]
#[test]
fn locked_windows_checkpoint_recovers_the_newer_synced_sidecar() {
    use std::os::windows::fs::OpenOptionsExt;

    let id = CurveId::Ecdlp36;
    let r = Reference::new(id).unwrap();
    let target = r
        .group
        .scale(&r.group.generator(), &BigUint::from(1234567u32));
    let w = r
        .states(&target, 42, 100)
        .into_iter()
        .find(|w| w.x.0[0] & 1 == 0)
        .unwrap();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "ecdlp-cuda-locked-checkpoint-{}-{nonce}.json",
        std::process::id()
    ));
    let snapshot = |ops| Snapshot {
        schema: SCHEMA.into(),
        curve: id.as_str().into(),
        target: hex::encode(r.group.key(&target)),
        seed: 42,
        dp_bits: 1,
        ops,
        compute_ms: ops,
        entries: vec![w],
    };
    let options = Options {
        device: 0,
        gpu_threads: 128,
        legacy_kernel: false,
        cubic_orbit: false,
        negation_orbit: false,
        walk_nonce: None,
        dp_bits: 1,
        seed: 42,
        seconds: 1,
        max_points: 10,
        checkpoint: Some(&path),
    };
    save(&path, snapshot(10)).unwrap();
    // Deny FILE_SHARE_DELETE to reproduce the real Windows replacement
    // failure while still allowing the reader to validate the old snapshot.
    let locked = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    save(&path, snapshot(20)).unwrap();
    assert_eq!(
        load_single(&path, id, &r, &target, &options, None)
            .unwrap()
            .1,
        10
    );
    assert!(crate::runtime::sidecar(&path, ".cuda.tmp").is_file());
    assert_eq!(load(&path, id, &r, &target, &options, None).unwrap().1, 20);
    drop(locked);
    save(&path, snapshot(30)).unwrap();
    assert!(!crate::runtime::sidecar(&path, ".cuda.tmp").exists());
    assert_eq!(load(&path, id, &r, &target, &options, None).unwrap().1, 30);
    fs::remove_file(path).unwrap();
}
#[test]
fn opposite_point_collision_in_existing_checkpoint_is_recovered_before_device_work() {
    for id in [CurveId::Ecdlp36, CurveId::Bn96] {
        let r = Reference::new(id).unwrap();
        let secret = BigUint::from(1234567u32);
        let target = r.group.scale(&r.group.generator(), &secret);
        let first = r
            .states(&target, 42, 100)
            .into_iter()
            .find(|w| w.x.0[0] & 1 == 0)
            .unwrap();
        let n = &r.c.n;
        let b2 = BigUint::from(9u32);
        let a2 = (n - (integer(first.a) + (integer(first.b) + &b2) * &secret) % n) % n;
        let opposite = r.group.scale(&r.point(first), &(n - BigUint::from(1u32)));
        let second = r.encode(opposite, a2, b2);
        assert!(r.valid(second));
        assert_eq!(first.x, second.x);
        assert_eq!(first.y, r.negative_y(second.y));
        let path = std::env::temp_dir().join(format!(
            "ecdlp-cuda-opposite-checkpoint-{}-{}.json",
            id.as_str(),
            std::process::id()
        ));
        let snapshot = Snapshot {
            schema: SCHEMA.into(),
            curve: id.as_str().into(),
            target: hex::encode(r.group.key(&target)),
            seed: 42,
            dp_bits: 1,
            ops: 1234,
            compute_ms: 56,
            entries: vec![first, second],
        };
        save(&path, snapshot).unwrap();
        let options = Options {
            device: 0,
            gpu_threads: 128,
            legacy_kernel: false,
            cubic_orbit: false,
            negation_orbit: false,
            walk_nonce: None,
            dp_bits: 1,
            seed: 42,
            seconds: 1,
            max_points: 10,
            checkpoint: Some(&path),
        };
        let (points, ops, ms) = load(&path, id, &r, &target, &options, None).unwrap();
        assert_eq!((ops, ms), (1234, 56));
        assert_eq!(
            checkpoint_opposite_collision(&points, &r, &target),
            Some(secret)
        );
        fs::remove_file(path).unwrap();
    }
}
fn check_checkpoint(id: CurveId) {
    let r = Reference::new(id).unwrap();
    let target = r
        .group
        .scale(&r.group.generator(), &BigUint::from(1234567u32));
    let o = Options {
        device: 0,
        gpu_threads: 128,
        legacy_kernel: false,
        cubic_orbit: false,
        negation_orbit: false,
        walk_nonce: None,
        dp_bits: 1,
        seed: 42,
        seconds: 1,
        max_points: 10,
        checkpoint: None,
    };
    let w = r
        .states(&target, 42, 100)
        .into_iter()
        .find(|w| w.x.0[0] & 1 == 0)
        .unwrap();
    let path = std::env::temp_dir().join(format!(
        "ecdlp-cuda-checkpoint-{}-{}.json",
        id.as_str(),
        std::process::id()
    ));
    let s = || Snapshot {
        schema: SCHEMA.into(),
        curve: id.as_str().into(),
        target: hex::encode(r.group.key(&target)),
        seed: 42,
        dp_bits: 1,
        ops: 1234,
        compute_ms: 56,
        entries: vec![w],
    };
    save(&path, s()).unwrap();
    let snapshot = s();
    let checksum = hex::encode(Sha256::digest(serde_json::to_vec(&snapshot).unwrap()));
    let standard = serde_json::to_vec(&Envelope {
        snapshot,
        sha256: checksum,
    })
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), standard);
    let (map, ops, ms) = load(&path, id, &r, &target, &o, None).unwrap();
    assert_eq!(ops, 1234);
    assert_eq!(ms, 56);
    assert_eq!(map[&(w.x, w.y)], w);
    let alternate = Options {
        legacy_kernel: true,
        ..o
    };
    assert_eq!(
        load(&path, id, &r, &target, &alternate, None).unwrap().1,
        ops
    );
    // A background writer must atomically replace an existing checkpoint.
    finish_checkpoint(start_checkpoint(&path, s())).unwrap();
    // An early return still waits for its writer before releasing the lock.
    drop(start_checkpoint(&path, s()));
    assert!(load(&path, id, &r, &target, &o, None).is_ok());
    assert!(load(&path, CurveId::Bn128, &r, &target, &o, None).is_err());
    let other = r.group.plus(&target, &r.group.generator());
    assert!(load(&path, id, &r, &other, &o, None).is_err());
    let limit = Options { max_points: 0, ..o };
    assert!(load(&path, id, &r, &target, &limit, None).is_err());
    let mut bad = s();
    bad.entries[0].a = r.params.n;
    save(&path, bad).unwrap();
    assert!(load(&path, id, &r, &target, &o, None).is_err());
    let mut bad = s();
    bad.entries.push(w);
    save(&path, bad).unwrap();
    assert!(load(&path, id, &r, &target, &o, None).is_err());
    save(&path, s()).unwrap();
    let mut text = fs::read_to_string(&path).unwrap();
    text = text.replace("1234", "1235");
    fs::write(&path, text).unwrap();
    assert!(load(&path, id, &r, &target, &o, None).is_err());
    fs::remove_file(path).unwrap();
}
#[test]
fn bn96_cubic_checkpoint_requires_canonical_orbit_records() {
    let id = CurveId::Bn96;
    let r = Reference::new(id).unwrap();
    let orbit = CubicOrbit::new(&r).unwrap();
    let target = r
        .group
        .scale(&r.group.generator(), &BigUint::from(1234567u32));
    let mask = 3;
    let original = r
        .states(&target, 42, 100)
        .into_iter()
        .find(|&w| orbit.distinguished(&r, w, mask) && orbit.canonical(&r, w) != w)
        .unwrap();
    let canonical = orbit.canonical(&r, original);
    assert!(r.valid(canonical));
    assert!(orbit.distinguished(&r, canonical, mask));
    let path = std::env::temp_dir().join(format!(
        "ecdlp-cuda-bn96-orbit-checkpoint-{}.json",
        std::process::id()
    ));
    let o = Options {
        device: 0,
        gpu_threads: 128,
        legacy_kernel: false,
        cubic_orbit: true,
        negation_orbit: false,
        walk_nonce: None,
        dp_bits: 2,
        seed: 42,
        seconds: 1,
        max_points: 10,
        checkpoint: Some(&path),
    };
    let mut snapshot = Snapshot {
        schema: CUBIC_SCHEMA.into(),
        curve: id.as_str().into(),
        target: hex::encode(r.group.key(&target)),
        seed: o.seed,
        dp_bits: o.dp_bits,
        ops: 1234,
        compute_ms: 56,
        entries: vec![canonical],
    };
    save(&path, snapshot.clone()).unwrap();
    let (points, ops, ms) = load(&path, id, &r, &target, &o, Some(&orbit)).unwrap();
    assert_eq!((ops, ms), (1234, 56));
    assert_eq!(points[&(canonical.x, canonical.y)], canonical);
    assert!(load(&path, id, &r, &target, &o, None).is_err());
    snapshot.entries = vec![original];
    save(&path, snapshot.clone()).unwrap();
    assert!(load(&path, id, &r, &target, &o, Some(&orbit)).is_err());
    snapshot.schema = SCHEMA.into();
    save(&path, snapshot).unwrap();
    assert!(load(&path, id, &r, &target, &o, Some(&orbit)).is_err());
    fs::remove_file(path).unwrap();
}
#[test]
fn nums_negation_checkpoint_isolated_and_canonical() {
    for id in [CurveId::Ecdlp64, CurveId::Ecdlp80, CurveId::Ecdlp96] {
        let r = Reference::new(id).unwrap();
        let orbit = CubicOrbit::new_negation(&r);
        let target = r
            .group
            .scale(&r.group.generator(), &BigUint::from(1234567u32));
        for w in r.states(&target, 42, 100) {
            let (canonical, phase) = orbit.canonical_position(&r, w);
            let opposite = Walk {
                y: r.negative_y(w.y),
                ..w
            };
            let (other, other_phase) = orbit.canonical_position(&r, opposite);
            assert_eq!(canonical.y.0[0] & 1, 0);
            assert_eq!((canonical.x, canonical.y), (other.x, other.y));
            assert_eq!(phase ^ other_phase, 1);
            assert!(r.valid(orbit.normalize(&r, canonical, phase)));
        }
        let original = r
            .states(&target, 42, 100)
            .into_iter()
            .find(|&w| orbit.distinguished(&r, w, 3) && orbit.canonical(&r, w) != w)
            .unwrap();
        let canonical = orbit.canonical(&r, original);
        assert!(r.valid(canonical));
        let path = std::env::temp_dir().join(format!(
            "ecdlp-cuda-{}-negation-checkpoint-{}.json",
            id.as_str(),
            std::process::id()
        ));
        let options = Options {
            device: 0,
            gpu_threads: 128,
            legacy_kernel: false,
            cubic_orbit: false,
            negation_orbit: true,
            walk_nonce: None,
            dp_bits: 2,
            seed: 42,
            seconds: 1,
            max_points: 10,
            checkpoint: Some(&path),
        };
        let mut snapshot = Snapshot {
            schema: NEGATION_SCHEMA.into(),
            curve: id.as_str().into(),
            target: hex::encode(r.group.key(&target)),
            seed: 42,
            dp_bits: 2,
            ops: 1234,
            compute_ms: 56,
            entries: vec![canonical],
        };
        save(&path, snapshot.clone()).unwrap();
        assert!(load(&path, id, &r, &target, &options, Some(&orbit)).is_ok());
        assert!(load(&path, id, &r, &target, &options, None).is_err());
        snapshot.entries = vec![original];
        save(&path, snapshot.clone()).unwrap();
        assert!(load(&path, id, &r, &target, &options, Some(&orbit)).is_err());
        snapshot.schema = "ecdlp-participant/cuda-mont96-negation-orbit/v1".into();
        save(&path, snapshot.clone()).unwrap();
        assert!(load(&path, id, &r, &target, &options, Some(&orbit)).is_err());
        snapshot.schema = SCHEMA.into();
        save(&path, snapshot).unwrap();
        assert!(load(&path, id, &r, &target, &options, Some(&orbit)).is_err());
        fs::remove_file(path).unwrap();
    }
}
#[test]
fn rebased_checkpoint_loads_with_stronger_mask_and_preserves_counters() {
    let id = CurveId::Ecdlp96;
    let r = Reference::new(id).unwrap();
    let target = r
        .group
        .scale(&r.group.generator(), &BigUint::from(1234567u32));
    let candidates = r.states(&target, 42, 100);
    let dropped = *candidates.iter().find(|w| w.x.0[0] & 3 == 2).unwrap();
    let retained = *candidates.iter().find(|w| w.x.0[0] & 3 == 0).unwrap();
    let directory = std::env::temp_dir();
    let source = directory.join(format!(
        "ecdlp-cuda-rebase-source-{}.json",
        std::process::id()
    ));
    let out = directory.join(format!(
        "ecdlp-cuda-rebase-output-{}.json",
        std::process::id()
    ));
    save(
        &source,
        Snapshot {
            schema: SCHEMA.into(),
            curve: id.as_str().into(),
            target: hex::encode(r.group.key(&target)),
            seed: 42,
            dp_bits: 1,
            ops: 1234,
            compute_ms: 56,
            entries: vec![dropped, retained],
        },
    )
    .unwrap();
    let report = rebase_checkpoint(&source, &out, 2).unwrap();
    assert_eq!(report["source_entries"], 2);
    assert_eq!(report["retained_entries"], 1);
    let o = Options {
        device: 0,
        gpu_threads: 128,
        legacy_kernel: false,
        cubic_orbit: false,
        negation_orbit: false,
        walk_nonce: None,
        dp_bits: 2,
        seed: 42,
        seconds: 1,
        max_points: 10,
        checkpoint: None,
    };
    let (points, ops, ms) = load(&out, id, &r, &target, &o, None).unwrap();
    assert_eq!((ops, ms), (1234, 56));
    assert_eq!(points.len(), 1);
    assert_eq!(points[&(retained.x, retained.y)], retained);
    assert!(rebase_checkpoint(&source, &out, 2).is_err());
    assert!(rebase_checkpoint(&source, &source, 2).is_err());
    assert!(rebase_checkpoint(&source, &directory.join("no-output.json"), 1).is_err());
    fs::remove_file(source).unwrap();
    fs::remove_file(out).unwrap();
}
#[test]
fn shared_kernel_recovers_a_nontrivial_36_bit_known_answer() {
    let r = Reference::new(CurveId::Ecdlp36).unwrap();
    let secret = BigUint::from(0x123456789u64);
    let target = r.group.scale(&r.group.generator(), &secret);
    let table = r.table(&target, 42);
    let mut states = r.states(&target, 13, BATCH);
    let mut points = Points::new();
    for _ in 0..1000000 {
        batch(&r, &mut states, &table);
        for &w in &states {
            if w.x.0[0] & 255 != 0 {
                continue;
            }
            if let Some(&old) = points.get(&(w.x, w.y)) {
                if let Some(d) = r.recover(&target, w, old) {
                    assert_eq!(d, secret);
                    return;
                }
            } else {
                points.insert((w.x, w.y), w);
            }
        }
    }
    panic!("known-answer collision not recovered within 8 million operations");
}
#[test]
#[ignore = "requires NVIDIA NVRTC on PATH, but does not require an NVIDIA GPU"]
fn nvrtc_compiles_device_kernels() {
    let ptx = compiled_kernels().unwrap();
    assert!(ptx.to_src().contains(".entry walk"));
    let old = Arc::downgrade(&ptx);
    drop(ptx);
    let again = std::thread::spawn(|| compiled_kernels().map_err(|e| e.to_string()))
        .join()
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&old.upgrade().unwrap(), &again));
    let bsgs = bsgs::kernels().unwrap();
    for name in [
        "bsgs_seed",
        "bsgs_build",
        "bsgs_search",
        "rho_sequence",
        "l2_walk",
        "l2_walk_cubic_orbit",
        "l2_canonicalize_initial",
        "l2_walk_negation_orbit",
        "l2_canonicalize_initial_negation",
    ] {
        assert!(bsgs.to_src().contains(&format!(".entry {name}")));
    }
    let second = std::thread::spawn(|| bsgs::kernels().map_err(|e| e.to_string()))
        .join()
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&bsgs, &second));
    let p96 = bsgs::p96_kernels().unwrap();
    assert!(p96.to_src().contains(".entry l2_walk"));
    assert_ne!(p96.to_src(), bsgs.to_src());
    let precomp = precomp::kernels().unwrap();
    for name in [
        "precomp_clear",
        "precomp_build",
        "precomp_search",
        "precomp_target",
    ] {
        assert!(precomp.to_src().contains(&format!(".entry {name}")));
    }
    let second = std::thread::spawn(|| precomp::kernels().map_err(|e| e.to_string()))
        .join()
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&precomp, &second));
    let p96_precomp = precomp::p96_kernels().unwrap();
    for name in ["precomp_build", "precomp_search", "precomp_target"] {
        assert!(p96_precomp.to_src().contains(&format!(".entry {name}")));
    }
    assert_ne!(p96_precomp.to_src(), precomp.to_src());
    for special in [false, true] {
        let cooperative = precomp::block_inv_kernels(special).unwrap();
        for name in ["precomp_build", "precomp_search", "precomp_target"] {
            assert!(cooperative.to_src().contains(&format!(".entry {name}")));
        }
        assert_ne!(cooperative.to_src(), precomp.to_src());
    }
}

#[test]
#[ignore = "requires an NVIDIA GPU and CUDA Toolkit; run on the target workstation"]
fn precomp_block_inverse_matches_cpu_and_default_walks() {
    for (id, specialized) in [
        (CurveId::Ecdlp36, false),
        (CurveId::Ecdlp96, false),
        (CurveId::Ecdlp96, true),
    ] {
        check_precomp_block_inverse(id, specialized);
    }
}

fn check_precomp_block_inverse(id: CurveId, specialized: bool) {
    let r = Reference::new(id).unwrap();
    let target = r.group.generator();
    let device = Device::new_variant(0, specialized).unwrap();
    let threads = 256usize;
    let params = device.stream.clone_htod(&[r.params]).unwrap();
    for exceptional in [false, true] {
        let mut states = r.states(&target, 43, threads * BATCH);
        let mut table = r.table(&target, 42);
        if exceptional {
            let high = &r.c.n - 1u32;
            let jump = r.encode(
                r.group.plus(
                    &r.group.scale(&r.group.generator(), &high),
                    &r.group.scale(&target, &high),
                ),
                high.clone(),
                high,
            );
            table.fill(jump);
            states[0] = jump;
            states[1] = r.encode(
                r.group.scale(&r.point(jump), &(&r.c.n - 1u32)),
                BigUint::one(),
                BigUint::one(),
            );
            states[2] = Walk::default();
        }
        let input = soa(&states, threads);
        for _ in 0..3 {
            for state in &mut states {
                let jump = table[selector(*state)];
                *state = r.encode(
                    r.group.plus(&r.point(*state), &r.point(jump)),
                    (integer(state.a) + integer(jump.a)) % &r.c.n,
                    (integer(state.b) + integer(jump.b)) % &r.c.n,
                );
            }
        }
        let expected = soa(&states, threads);
        let table = device.stream.clone_htod(&table).unwrap();
        for cooperative in [false, true] {
            let ptx = if cooperative {
                precomp::block_inv_kernels(specialized)
            } else if specialized {
                precomp::p96_kernels()
            } else {
                precomp::kernels()
            }
            .unwrap();
            let module = device.context.load_module((*ptx).clone()).unwrap();
            let kernel = module.load_function("precomp_search").unwrap();
            let mut states = device.stream.clone_htod(&input).unwrap();
            let mut prefix = device
                .stream
                .alloc_zeros::<u32>(threads * BATCH * 3)
                .unwrap();
            let mut keys = device.stream.clone_htod(&vec![u32::MAX; 1024]).unwrap();
            let mut values = device.stream.alloc_zeros::<u32>(1024 * 3).unwrap();
            let mut count = device.stream.alloc_zeros::<u32>(1).unwrap();
            let mut error = device.stream.alloc_zeros::<u32>(1).unwrap();
            let mut answer = device.stream.alloc_zeros::<u32>(9).unwrap();
            // Search an empty table, so the kernel exercises every walk step
            // without publishing candidates or spending time on a large cache.
            unsafe {
                device
                    .stream
                    .launch_builder(&kernel)
                    .arg(&mut states)
                    .arg(&mut prefix)
                    .arg(&table)
                    .arg(&params)
                    .arg(&mut keys)
                    .arg(&mut values)
                    .arg(&1023u32)
                    .arg(&3u32)
                    .arg(&mut count)
                    .arg(&0u32)
                    .arg(&mut error)
                    .arg(&mut answer)
                    .arg(&(threads as u32))
                    .arg(&3u32)
                    .arg(&0u32)
                    .launch(LaunchConfig {
                        grid_dim: (2, 1, 1),
                        block_dim: (128, 1, 1),
                        shared_mem_bytes: 0,
                    })
                    .unwrap();
            }
            assert_eq!(device.stream.clone_dtoh(&error).unwrap(), [0]);
            assert_eq!(device.stream.clone_dtoh(&count).unwrap(), [0]);
            assert_eq!(device.stream.clone_dtoh(&states).unwrap(), expected);
        }
    }
}
#[test]
#[ignore = "requires an NVIDIA GPU and CUDA Toolkit; run cuda-check on the target workstation"]
fn hardware_self_test_and_small_known_answer() {
    diagnose(0).unwrap();
    let r = Reference::new(CurveId::Ecdlp36).unwrap();
    let secret = BigUint::from(0x123456789u64);
    let target = r.group.scale(&r.group.generator(), &secret);
    for legacy_kernel in [false, true] {
        let s = solve(
            CurveId::Ecdlp36,
            &target,
            Options {
                device: 0,
                gpu_threads: 32768,
                legacy_kernel,
                cubic_orbit: false,
                negation_orbit: false,
                walk_nonce: None,
                dp_bits: 10,
                seed: 42,
                seconds: 120,
                max_points: 1000000,
                checkpoint: None,
            },
        )
        .unwrap();
        assert_eq!(s.scalar, Some(secret.clone()));
    }
}
