use super::*;

fn context() -> Context {
    context_for(CurveId::Ecdlp36)
}
fn context_for(id: CurveId) -> Context {
    let proof = crate::tests::fixture();
    let reference = Reference::new(id).unwrap();
    let key = derive_public_key(
        id,
        proof.beacon.round,
        &randomness_bytes(&proof.beacon.randomness).unwrap(),
    )
    .unwrap();
    let target = reference.group.target(&key).unwrap();
    let job = Job {
        schema: SCHEMA.into(),
        created_utc: chrono::Utc::now().to_rfc3339(),
        engine: ENGINE.into(),
        engine_sha256: engine_hash(),
        curve: id.as_str().into(),
        handle: proof.handle,
        beacon: proof.beacon,
        seed: 42,
        dp_bits: 1,
        public_key: key.compressed_hex,
        table_sha256: table_hash(&reference, &target, 42),
    };
    Context::from_manifest(Manifest {
        job_id: hex::encode(job_id(&job).unwrap()),
        job,
        max_points: 10000,
        max_journal_bytes: 1 << 20,
    })
    .unwrap()
}
fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "ecdlp-cluster-{name}-{}-{}.log",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ))
}
fn endpoint(c: &Context, mut a: u32, b: u32) -> Walk {
    loop {
        let a_bn = BigUint::from(a);
        let b = BigUint::from(b);
        let q = c.reference.group.plus(
            &c.reference
                .group
                .scale(&c.reference.group.generator(), &a_bn),
            &c.reference.group.scale(&c.target, &b),
        );
        let w = c.reference.encode(q, a_bn, b);
        if c.reference.valid(w) && w.x.0[0] & ((1 << c.manifest.job.dp_bits) - 1) == 0 {
            return w;
        }
        // Do not assume a synthetic point is distinguished merely because it is valid.
        let next = integer(w.a).to_u32_digits()[0] + 1;
        a = next;
    }
}
fn batch(c: &Context, worker: u8, records: Vec<Walk>) -> Batch {
    Batch {
        job_id: c.id,
        worker: [worker; 16],
        sequence: 1,
        ops: 1000,
        records,
    }
}
#[test]
fn cross_worker_collision_survives_ack_loss_replay_and_restart() {
    for id in [CurveId::Ecdlp36, CurveId::Bn96] {
        check_cross_worker_collision(id);
    }
}
fn check_cross_worker_collision(id: CurveId) {
    let mut c = context_for(id);
    // Store-component known-answer test. Production Context::from_manifest
    // separately binds the target to its signed beacon (tested below).
    let secret = if id == CurveId::Bn96 {
        (BigUint::from(1u32) << 90) + 1234567u32
    } else {
        BigUint::from(1234567u32)
    };
    c.target = c
        .reference
        .group
        .scale(&c.reference.group.generator(), &secret);
    let first = endpoint(&c, 1234, 5);
    let n = &c.reference.c.n;
    let b2 = BigUint::from(9u32);
    let a2 = (integer(first.a) + n - (BigUint::from(4u32) * &secret) % n) % n;
    let second = c.reference.encode(c.reference.point(first), a2, b2);
    assert_eq!(
        c.reference.expected(second, &c.target),
        c.reference.point(first)
    );
    let path = temp("cross-worker");
    let one = batch(&c, 1, vec![first]).encode();
    let two = batch(&c, 2, vec![second]).encode();
    {
        let mut store = Store::open(&path, &c).unwrap();
        store.ingest(&one).unwrap(); // ACK intentionally discarded.
        assert!(store.recovered.is_none());
    }
    {
        let mut store = Store::open(&path, &c).unwrap();
        let bytes = store.bytes;
        assert_eq!(store.ingest(&one).unwrap()["replayed"], true);
        assert_eq!(store.bytes, bytes);
        assert_eq!(store.ops, 1000);
        let mut conflict = batch(&c, 1, vec![first]);
        conflict.ops = 1001;
        assert!(store.ingest(&conflict.encode()).is_err());
        store.ingest(&two).unwrap();
        assert_eq!(store.recovered, Some(secret.clone()));
        assert_eq!(store.workers.len(), 2);
        assert_eq!(store.points.len(), 1);
        assert_eq!(store.ops, 2000);
    }
    let reopened = Store::open(&path, &c).unwrap();
    assert_eq!(reopened.recovered, Some(secret));
    assert_eq!(reopened.ops, 2000);
    drop(reopened);
    fs::remove_file(path).unwrap();
}

#[test]
fn opposite_point_collision_survives_cluster_journal_replay() {
    for id in [CurveId::Ecdlp36, CurveId::Bn96] {
        let mut c = context_for(id);
        let secret = BigUint::from(1234567u32);
        c.target = c
            .reference
            .group
            .scale(&c.reference.group.generator(), &secret);
        c.manifest.max_points = 1;
        let first = endpoint(&c, 1234, 5);
        let n = &c.reference.c.n;
        let b2 = BigUint::from(9u32);
        let a2 = (n - (integer(first.a) + (integer(first.b) + &b2) * &secret) % n) % n;
        let opposite = c
            .reference
            .group
            .scale(&c.reference.point(first), &(n - BigUint::from(1u32)));
        let second = c.reference.encode(opposite, a2, b2);
        assert!(c.reference.valid(second));
        assert_eq!(first.x, second.x);
        assert_eq!(first.y, c.reference.negative_y(second.y));
        let path = temp("opposite-worker");
        let one = batch(&c, 1, vec![first]).encode();
        let two = batch(&c, 2, vec![second]).encode();
        {
            let mut store = Store::open(&path, &c).unwrap();
            store.ingest(&one).unwrap();
            assert!(store.recovered.is_none());
            store.ingest(&two).unwrap();
            assert_eq!(store.recovered, Some(secret.clone()));
            assert_eq!(store.points.len(), 1);
        }
        let reopened = Store::open(&path, &c).unwrap();
        assert_eq!(reopened.recovered, Some(secret));
        assert_eq!(reopened.ops, 2000);
        drop(reopened);
        fs::remove_file(path).unwrap();
    }
}
#[test]
fn journal_repairs_only_incomplete_unacknowledged_tail_and_rejects_corruption() {
    let c = context();
    let path = temp("torn");
    let payload = batch(&c, 1, vec![endpoint(&c, 100, 2)]).encode();
    let mut store = Store::open(&path, &c).unwrap();
    store.ingest(&payload).unwrap();
    let good = store.bytes;
    let partial_body = [store.frame_header(payload.len()).as_slice(), &payload[..20]].concat();
    drop(store);
    let original = fs::read(&path).unwrap();
    for tail in [vec![1, 2], partial_body] {
        let mut damaged = original.clone();
        damaged.extend(tail);
        fs::write(&path, &damaged).unwrap();
        let repaired = Store::open(&path, &c).unwrap();
        assert_eq!(repaired.bytes, good);
        assert_eq!(repaired.ops, 1000);
        drop(repaired);
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    let mut corrupt = original.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    fs::write(&path, &corrupt).unwrap();
    assert!(Store::open(&path, &c).is_err());
    assert_eq!(fs::read(&path).unwrap(), corrupt); // Never silently discard a complete frame.
    let mut corrupt_header = original.clone();
    corrupt_header[HEADER as usize] ^= 1;
    fs::write(&path, &corrupt_header).unwrap();
    assert!(Store::open(&path, &c).is_err());
    assert_eq!(fs::read(&path).unwrap(), corrupt_header);
    fs::remove_file(path).unwrap();
}

#[test]
fn failed_write_requires_replay_and_journal_has_an_exclusive_os_lock() {
    let c = context();
    let path = temp("write-error");
    // An interrupted initial header is safe to finish: it contains no ACKed batches.
    fs::write(&path, &MAGIC[..3]).unwrap();
    let mut store = Store::open(&path, &c).unwrap();
    assert!(Store::open(&path, &c).is_err());
    let payload = batch(&c, 1, vec![endpoint(&c, 100, 2)]).encode();
    store.file = File::open(&path).unwrap(); // Actual OS write failure on a read-only handle.
    assert!(store.ingest(&payload).is_err());
    assert!(store.poisoned);
    assert_eq!(store.bytes, HEADER);
    assert_eq!(store.ops, 0);
    store.file = File::options().read(true).write(true).open(&path).unwrap();
    assert!(store.ingest(&payload).is_err());
    drop(store);
    let mut recovered = Store::open(&path, &c).unwrap();
    recovered.ingest(&payload).unwrap();
    assert_eq!(recovered.ops, 1000);
    drop(recovered);
    fs::remove_file(&path).unwrap();
    fs::remove_file(runtime::sidecar(&path, ".lock")).unwrap();
}
#[test]
fn invalid_identity_records_sequences_and_limits_have_no_durable_side_effects() {
    let mut c = context();
    c.manifest.max_points = 1;
    let path = temp("invalid");
    let one = endpoint(&c, 100, 3);
    let two = endpoint(&c, 1000, 7);
    assert_ne!((one.x, one.y), (two.x, two.y));
    let mut store = Store::open(&path, &c).unwrap();
    for variant in 0..6 {
        let mut bad = batch(&c, 1, vec![one]);
        match variant {
            0 => bad.job_id[0] ^= 1,
            1 => bad.worker = [0; 16],
            2 => bad.sequence = 2,
            3 => bad.records[0].a = c.reference.params.n,
            4 => bad.records[0].x = c.reference.params.p,
            _ => bad.records.push(two),
        }
        assert!(store.ingest(&bad.encode()).is_err(), "variant {variant}");
        assert_eq!(store.bytes, HEADER);
        assert_eq!(store.ops, 0);
        assert!(store.points.is_empty());
    }
    let payload = batch(&c, 1, vec![one]).encode();
    store.ingest(&payload).unwrap();
    let original = fs::read(&path).unwrap();
    assert!(store.ingest(&payload[..payload.len() - 1]).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    drop(store);
    let mut other = context();
    other.id[0] ^= 1;
    assert!(Store::open(&path, &other).is_err());
    fs::remove_file(path).unwrap();
}
#[test]
fn job_identity_binds_beacon_target_table_and_engine() {
    let c = context();
    let json = serde_json::to_value(&c.manifest).unwrap();
    for field in [
        "engine",
        "engine_sha256",
        "public_key",
        "table_sha256",
        "seed",
        "dp_bits",
        "handle",
    ] {
        let mut changed = json.clone();
        if field == "seed" {
            changed["job"][field] = 43.into();
        } else if field == "dp_bits" {
            changed["job"][field] = 2.into();
        } else {
            changed["job"][field] = "changed".into();
        }
        assert!(
            Context::from_manifest(serde_json::from_value(changed).unwrap()).is_err(),
            "{field}"
        );
    }
    // Changing only the digest cannot make a forged target valid.
    let mut manifest: Manifest = serde_json::from_value(json).unwrap();
    manifest.job.public_key = "00".into();
    manifest.job_id = hex::encode(job_id(&manifest.job).unwrap());
    assert!(Context::from_manifest(manifest).is_err());
}

#[cfg(feature = "cuda")]
#[test]
fn independent_production_kernel_workers_merge_a_real_daily_target_and_save_a_proof() {
    extern "C" {
        fn host_batch(w: *mut Walk, table: *const Walk, params: *const Params);
    }
    let mut c = context();
    c.manifest.job.dp_bits = 8;
    c.id = job_id(&c.manifest.job).unwrap();
    c.manifest.job_id = hex::encode(c.id);
    c.manifest.max_points = 100000;
    c.manifest.max_journal_bytes = 1 << 26;
    let directory = temp("kernel-workers").with_extension("dir");
    fs::create_dir(&directory).unwrap();
    let path = directory.join("points.log");
    let mut journal = Store::open(&path, &c).unwrap();
    let table = c.reference.table(&c.target, c.manifest.job.seed);
    let mut states = [
        c.reference.states(&c.target, 123, 8),
        c.reference.states(&c.target, 456, 8),
    ];
    let mut sequences = [0u64; 2];
    let mut owners = HashMap::new();
    let mut cross = false;
    for _ in 0..1024 {
        for worker in 0..2 {
            let mut records = Vec::new();
            for _ in 0..1024 {
                // SAFETY: exactly eight initialized Walks and 64 table entries;
                // host_batch executes the production C++/CUDA arithmetic on CPU.
                unsafe {
                    host_batch(
                        states[worker].as_mut_ptr(),
                        table.as_ptr(),
                        &c.reference.params,
                    )
                };
                for &w in &states[worker] {
                    if w.x.0[0] & 255 != 0 || (w.x == U::default() && w.y == U::default()) {
                        continue;
                    }
                    if let Some(&(old, owner)) = owners.get(&(w.x, w.y)) {
                        if owner != worker && c.reference.recover(&c.target, old, w).is_some() {
                            cross = true;
                        }
                    } else {
                        owners.insert((w.x, w.y), (w, worker));
                    }
                    records.push(w);
                }
            }
            sequences[worker] += 1;
            let payload = Batch {
                job_id: c.id,
                worker: [worker as u8 + 1; 16],
                sequence: sequences[worker],
                ops: 8192,
                records,
            }
            .encode();
            journal.ingest(&payload).unwrap();
        }
        if cross {
            break;
        }
    }
    assert!(
        cross,
        "no cross-worker production-kernel collision within 16 million operations"
    );
    assert!(journal.recovered.is_some());
    journal.save_proof(&directory).unwrap();
    let proof_path = directory.join("proof.json");
    let original = fs::read(&proof_path).unwrap();
    let proof = crate::read_proof(&proof_path).unwrap();
    crate::verify(&proof).unwrap();
    assert_eq!(proof.curve_id, "ecdlp-36");
    assert_eq!(proof.beacon.round, c.manifest.job.beacon.round);
    assert!(proof.compute_ms > 0);
    drop(journal);
    let replay = Store::open(&path, &c).unwrap();
    assert!(replay.recovered.is_some());
    replay.save_proof(&directory).unwrap();
    assert_eq!(fs::read(&proof_path).unwrap(), original);
    drop(replay);
    for entry in fs::read_dir(&directory).unwrap() {
        fs::remove_file(entry.unwrap().path()).unwrap();
    }
    fs::remove_dir(directory).unwrap();
}
