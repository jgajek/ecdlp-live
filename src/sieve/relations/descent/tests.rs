use super::*;
fn control() -> Control {
    Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
fn config() -> Config {
    Config {
        radius: 16,
        b_max: 16,
        large_prime_bound: 100000,
        large_primes: 3,
        cofactor_work: 100000,
    }
}
fn base() -> Arc<FactorBase> {
    Arc::new(
        FactorBase::construct(polynomial::Certificate::for_curve("ss-36").unwrap(), 10).unwrap(),
    )
}
fn directory() -> PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ecdlp-descent-{}-{nonce}", std::process::id()))
}
fn cleanup(path: PathBuf) {
    let resolved = fs::canonicalize(&path).unwrap();
    let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    assert_eq!(resolved.parent(), Some(temp.as_path()));
    assert!(resolved
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("ecdlp-descent-"));
    fs::remove_dir_all(resolved).unwrap();
}
#[test]
fn targeted_journals_resume_repair_torn_prefix_and_reject_changed_manifests() {
    let collector = Collector::new(base(), &config()).unwrap();
    let job = collector.job(0, 17, 9).unwrap().unwrap();
    let dir = directory();
    let first = collector.progress(&dir, &job, &control()).unwrap();
    assert_eq!(first.cursor, 0);
    assert!(first.source.rows.is_empty());
    let next = collector.advance(&dir, &job, 2, &control()).unwrap();
    assert_eq!(next.source.rows.len(), 2);
    next.source.verify().unwrap();
    let path = dir.join("relations.bin");
    let original = fs::read(&path).unwrap();
    use std::io::Write;
    fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(&[16, 0])
        .unwrap();
    let repaired = collector.progress(&dir, &job, &control()).unwrap();
    assert_eq!(repaired.cursor, next.cursor);
    assert_eq!(fs::read(&path).unwrap(), original);
    let stopped = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(collector.advance(&dir, &job, 1, &stopped).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    let manifest = dir.join("manifest.json");
    let mut changed = job.clone();
    changed.radius += 1;
    runtime::atomic_json(&manifest, &changed).unwrap();
    assert!(collector.progress(&dir, &job, &control()).is_err());
    runtime::atomic_json(&manifest, &job).unwrap();
    let further = collector.advance(&dir, &job, 2, &control()).unwrap();
    assert!(further.cursor > next.cursor);
    assert_eq!(further.source.rows.len(), 4);
    further.source.verify().unwrap();
    cleanup(dir);
}
#[test]
fn targeted_preflight_and_zero_row_progress_do_not_relax_geometry_or_prime_rules() {
    let collector = Collector::new(base(), &config()).unwrap();
    assert!(collector.job(0, 15, 2).is_err());
    assert!(collector.job(0, 17, 0).is_err());
    let mut huge = config();
    huge.radius = 1000000;
    huge.b_max = 1;
    let other = Collector::new(base(), &huge).unwrap();
    assert!(other.job(0, 17, 9).unwrap().is_none());
    let mut bad = config();
    bad.large_primes = 4;
    assert!(Collector::new(base(), &bad).is_err());
    let dir = directory();
    let job = collector.job(0, 17, 9).unwrap().unwrap();
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("relations.bin"), b"orphan").unwrap();
    assert!(collector.progress(&dir, &job, &control()).is_err());
    cleanup(dir);
}
