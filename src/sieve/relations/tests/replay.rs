use super::*;
use crate::sieve::linear::Control;
use std::{
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

fn work(threads: usize) -> Control {
    let mut c = Control::new(
        Instant::now() + Duration::from_secs(120),
        Arc::new(AtomicBool::new(false)),
    );
    c.set_threads(threads).unwrap();
    c
}
fn source() -> Snapshot {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../fixtures/sieve-unit-class-ss36.json"
    ))
    .unwrap();
    serde_json::from_value(fixture["source"].clone()).unwrap()
}

#[test]
fn controlled_replay_preserves_real_rows_and_object_bound_base_verification() {
    let source = source();
    assert!(source.rows.len() > 3 * 64);
    let bytes = serde_json::to_vec(&source).unwrap();
    let digest = source.digest().unwrap();
    source.verify().unwrap();
    let base = VerifiedBase::new(source.manifest.base().clone()).unwrap();
    for threads in [1, 3] {
        let c = work(threads);
        source.verify_controlled(&c).unwrap();
        base.verify_controlled(&source, &c).unwrap();
        assert_eq!(c.applications, 0);
    }
    let mut copied = source.clone();
    Arc::make_mut(&mut copied.manifest.factor_base);
    assert!(base.verify_controlled(&copied, &work(3)).is_err());
    assert_eq!(bytes, serde_json::to_vec(&source).unwrap());
    assert_eq!(digest, source.digest().unwrap());
}

#[test]
fn controlled_replay_rejects_corruption_including_partition_boundaries() {
    let original = source();
    let chunk = original.rows.len().div_ceil(3);
    for kind in 0..9 {
        let mut source = original.clone();
        let last = source.rows.len() - 1;
        match kind {
            0 => source.rows[chunk].index = source.rows[chunk - 1].index,
            1 => source.rows.swap(chunk - 1, chunk),
            2 => source.rows[last].forms[0] = "0".into(),
            3 => source.rows[last].powers[0][0].exponent = u32::MAX,
            4 => source.rows[last].powers[0][0].root = u64::MAX,
            5 => source.rows[last].full_maps[1][1] = "0".into(),
            6 => source.rows[last].quadratic_denominator_exponent = 0,
            7 => source.rows[last].quartic_two_exponent ^= 1,
            _ => source.manifest.quadratic_denominator.norm = "0".into(),
        }
        let before = serde_json::to_vec(&source).unwrap();
        assert!(source.verify().is_err(), "serial corruption {kind}");
        assert!(
            source.verify_controlled(&work(3)).is_err(),
            "parallel corruption {kind}"
        );
        assert_eq!(before, serde_json::to_vec(&source).unwrap());
    }
    let stopped = Control::new(
        Instant::now() + Duration::from_secs(120),
        Arc::new(AtomicBool::new(true)),
    );
    let expired = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    for c in [stopped, expired] {
        let message = original.verify_controlled(&c).unwrap_err().to_string();
        assert!(message.contains("stopped before a verified result"));
    }
}

#[test]
fn replay_contexts_share_immutable_tables_and_keep_private_lazy_caches() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        for mode in 0..3 {
            let mut job = job(curve, 257);
            if mode == 1 {
                job.quadratic_exceptions = Some(exceptional::Version::MaximalOrderAntiV1);
            } else if mode == 2 {
                let (q, r) = job.base().entries(1)[0];
                job.special_q = Some(lattice::Plan::new(1, q.into(), r.into()).unwrap());
                job.method = LATTICE_METHOD.into();
            }
            let original = Context::new(&job).unwrap();
            original.prime_cache.borrow_mut().insert(101);
            let expected: Vec<_> = (0..32).map(|i| original.pair(&job, i)).collect();
            let seed = original.replay_seed();
            work(3)
                .run_workers(3, |_| {
                    let local = seed.context().map_err(|e| e.to_string())?;
                    assert!(Arc::ptr_eq(seed.entries, &local.entries));
                    assert!(Arc::ptr_eq(seed.ideals, &local.ideals));
                    assert!(Arc::ptr_eq(seed.maps, &local.maps));
                    assert!(local.prime_cache.borrow().is_empty());
                    assert!(local.sieve.get().is_none());
                    assert_eq!(local.exceptions.is_some(), mode == 1);
                    for (index, &pair) in expected.iter().enumerate() {
                        assert_eq!(local.pair(&job, index as u64), pair);
                    }
                    Ok(())
                })
                .unwrap();
            assert!(original.prime_cache.borrow().contains(&101));
            assert!(original.sieve.get().is_none());
        }
    }
}
