use super::*;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ecdlp-field-results-{}-{nonce}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let path = fs::canonicalize(&self.0).unwrap();
        let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
        assert_eq!(path.parent(), Some(temp.as_path()));
        assert!(path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("ecdlp-field-results-"));
        fs::remove_dir_all(path).unwrap();
    }
}
fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(180),
        Arc::new(AtomicBool::new(false)),
    )
}
fn cache(temp: &Temp, curve: &str) -> Cache {
    Cache::new(
        temp.0.join("field-results"),
        polynomial::Certificate::for_curve(curve).unwrap(),
    )
    .unwrap()
}
fn input(cache: &Cache, exponent: u32, scale: u32) -> Fp2 {
    let group = Supersingular::new(CurveId::from_str(cache.polynomial.curve()).unwrap()).unwrap();
    let g = super::super::super::super::generator(&cache.polynomial, &group.n).unwrap();
    element(&g, &group.p)
        .unwrap()
        .pow(&exponent.into(), &group.p)
        .multiply(
            &Fp2 {
                re: scale.into(),
                im: BigUint::zero(),
            },
            &group.p,
        )
}
#[test]
fn every_ss_width_reuses_only_the_exact_verified_polynomial_and_input() {
    for curve in ["ss-36", "ss-52", "ss-128", "ss-192", "ss-256"] {
        let temp = Temp::new();
        let c = cache(&temp, curve);
        let ctl = control();
        let z = input(&c, 123456789, 7);
        assert!(c.load(&z, Purpose::Field, &ctl).unwrap().is_none());
        c.store(&z, &123456789u32.into(), Purpose::Field, &ctl)
            .unwrap();
        assert_eq!(
            c.load(&z, Purpose::Field, &ctl).unwrap(),
            Some(123456789u32.into())
        );
        let path = c.path(&Cache::coordinates(&z), Purpose::Field).unwrap();
        let bytes = fs::read(&path).unwrap();
        c.store(&z, &123456789u32.into(), Purpose::Field, &ctl)
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        // Rational scaling preserves the ell-primary log, but is another input.
        let other = input(&c, 123456789, 11);
        assert!(c.load(&other, Purpose::Field, &ctl).unwrap().is_none());
        fs::copy(
            &path,
            c.path(&Cache::coordinates(&other), Purpose::Field).unwrap(),
        )
        .unwrap();
        assert!(c.load(&other, Purpose::Field, &ctl).is_err());
    }
}
#[test]
fn corruption_wrong_polynomials_and_cancelled_reads_never_become_hits_or_overwrites() {
    let temp = Temp::new();
    let c = cache(&temp, "ss-36");
    let ctl = control();
    let z = input(&c, 19, 1);
    c.store(&z, &19u32.into(), Purpose::Field, &ctl).unwrap();
    let path = c.path(&Cache::coordinates(&z), Purpose::Field).unwrap();
    let original = fs::read(&path).unwrap();
    let mut proof: Proof = serde_json::from_slice(&original).unwrap();
    proof.logarithm = "14".into();
    let bad = serde_json::to_vec(&proof).unwrap();
    fs::write(&path, &bad).unwrap();
    assert!(c.load(&z, Purpose::Field, &ctl).is_err());
    assert!(c.store(&z, &19u32.into(), Purpose::Field, &ctl).is_err());
    assert_eq!(fs::read(&path).unwrap(), bad);
    fs::write(&path, &original).unwrap();
    let stopped = linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(c.load(&z, Purpose::Field, &stopped).is_err());
    assert!(c
        .store(&z, &19u32.into(), Purpose::Field, &stopped)
        .is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    let other_temp = Temp::new();
    let other = cache(&other_temp, "ss-52");
    let other_z = input(&other, 19, 1);
    other
        .store(&other_z, &19u32.into(), Purpose::Field, &ctl)
        .unwrap();
    fs::copy(
        other
            .path(&Cache::coordinates(&other_z), Purpose::Field)
            .unwrap(),
        &path,
    )
    .unwrap();
    assert!(c.load(&z, Purpose::Field, &ctl).is_err());
}
#[test]
fn reserved_generator_survives_a_full_ordinary_cache_and_promotes_a_generic_answer() {
    let temp = Temp::new();
    let c = cache(&temp, "ss-36");
    let ctl = control();
    for i in 1..=MAX_FIELDS as u32 {
        c.store(&input(&c, i, 1), &i.into(), Purpose::Field, &ctl)
            .unwrap();
    }
    let oldest = c
        .path(&Cache::coordinates(&input(&c, 1, 1)), Purpose::Field)
        .unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&oldest)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH))
        .unwrap();
    let z = input(&c, 100, 1);
    c.store(&z, &100u32.into(), Purpose::Field, &ctl).unwrap();
    assert!(!oldest.exists());
    assert_eq!(
        c.load(&z, Purpose::Field, &ctl).unwrap(),
        Some(100u32.into())
    );
    c.store(&z, &100u32.into(), Purpose::CurveGenerator, &ctl)
        .unwrap();
    assert_eq!(
        c.load(&z, Purpose::Field, &ctl).unwrap(),
        Some(100u32.into())
    );
    assert_eq!(
        c.load(&z, Purpose::CurveGenerator, &ctl).unwrap(),
        Some(100u32.into())
    );
    assert_eq!(fs::read_dir(&c.directory).unwrap().count(), MAX_FIELDS + 1);
    let different = input(&c, 101, 1);
    assert!(c.load(&different, Purpose::CurveGenerator, &ctl).is_err());
    fs::copy(
        c.directory.join(GENERATOR),
        c.path(&Cache::coordinates(&different), Purpose::Field)
            .unwrap(),
    )
    .unwrap();
    assert!(Cache::new(c.directory.clone(), c.polynomial.clone()).is_err());
    let temp = Temp::new();
    let c = cache(&temp, "ss-36");
    let z = input(&c, 17, 1);
    c.store(&z, &17u32.into(), Purpose::Field, &ctl).unwrap();
    assert_eq!(
        c.load(&z, Purpose::CurveGenerator, &ctl).unwrap(),
        Some(17u32.into())
    );
    c.store(&z, &17u32.into(), Purpose::CurveGenerator, &ctl)
        .unwrap();
    assert!(c.directory.join(GENERATOR).exists());
}
#[test]
fn pending_partial_publications_are_ignored_replaced_and_structurally_bounded() {
    let temp = Temp::new();
    let c = cache(&temp, "ss-36");
    let ctl = control();
    let z = input(&c, 7, 1);
    fs::create_dir_all(&c.directory).unwrap();
    let uncommitted = Proof {
        schema: SCHEMA.into(),
        polynomial: c.polynomial.clone(),
        element: Cache::coordinates(&z),
        logarithm: "7".into(),
    };
    fs::write(
        c.directory.join(PENDING),
        serde_json::to_vec(&uncommitted).unwrap(),
    )
    .unwrap();
    assert!(c.load(&z, Purpose::Field, &ctl).unwrap().is_none());
    fs::write(c.directory.join(PENDING), b"{\"schema\":").unwrap();
    assert!(c.load(&z, Purpose::Field, &ctl).unwrap().is_none());
    c.store(&z, &7u32.into(), Purpose::Field, &ctl).unwrap();
    assert!(!c.directory.join(PENDING).exists());
    assert_eq!(c.load(&z, Purpose::Field, &ctl).unwrap(), Some(7u32.into()));
    fs::write(c.directory.join("unknown"), b"{}").unwrap();
    assert!(c.load(&z, Purpose::Field, &ctl).is_err());
    fs::remove_file(c.directory.join("unknown")).unwrap();
    fs::write(
        c.directory.join(PENDING),
        vec![b' '; MAX_BYTES as usize + 1],
    )
    .unwrap();
    assert!(Cache::new(c.directory.clone(), c.polynomial.clone()).is_err());
}
