use super::*;
use crate::sieve::logarithms::values::descent::{workspace_cached_curve, workspace_lift};

fn vector() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../../../../fixtures/sieve-recursive-descent-ss36.json"
    ))
    .unwrap()
}
fn assumed_base() -> Verified {
    // Search/implication test assumptions only. Production uses load(), which
    // requires the complete source, rank, residual and unit-image witnesses.
    let source: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../../../fixtures/sieve-unit-class-ss36.json"
    ))
    .unwrap();
    let source: Snapshot = serde_json::from_value(source["source"].clone()).unwrap();
    let unit: units::Certificate = serde_json::from_str(include_str!(
        "../../../../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let (_, mut context) = construct(&source, unit).unwrap();
    let v = vector();
    context.columns = v["known"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| serde_json::from_value(x["column"].clone()).unwrap())
        .collect();
    let values = v["known"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["logarithm"].clone())
        .collect::<Vec<_>>();
    let unit_value = v["known"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["column"]["kind"] == "quadratic-unit")
        .unwrap()["logarithm"]
        .clone();
    let order = Supersingular::new(CurveId::Ss36).unwrap().n;
    let record = serde_json::from_value(serde_json::json!({
        "schema":"ecdlp-participant/sieve-field-logs/v1","method":"unique-phi8-frobenius-virtual-logs/v1","curve":"ss-36",
        "source_sha256":"0".repeat(64),"system_sha256":"0".repeat(64),"context_sha256":"0".repeat(64),"solution_sha256":"0".repeat(64),"rank_sha256":"0".repeat(64),
        "field_generator":context.field_generator,"values":values,"quartic_unit_log":BigUint::from(8u32).modinv(&order).unwrap().to_str_radix(16),
        "quadratic_unit_log":unit_value,"quadratic_unit_image":["0","0"],"factor_base_logs_certified":true,"complete_nfs":false
    })).unwrap();
    Verified {
        exceptional_primes: exceptional_primes(std::slice::from_ref(&source)),
        context,
        record,
    }
}
fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(180),
        Arc::new(AtomicBool::new(false)),
    )
}
fn directory() -> PathBuf {
    std::env::temp_dir().join(format!(
        "ecdlp-forest-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}
fn cleanup(path: &Path) {
    let resolved = fs::canonicalize(path).unwrap();
    assert_eq!(
        resolved.parent(),
        Some(fs::canonicalize(std::env::temp_dir()).unwrap().as_path())
    );
    assert!(resolved
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("ecdlp-forest-"));
    fs::remove_dir_all(resolved).unwrap();
}
fn prepare(base: &Verified, directory: &Path) {
    let v = vector();
    let polynomial = crate::sieve::polynomial::Certificate::for_curve("ss-36").unwrap();
    let plan = ForestPlan {
        schema: FOREST.into(),
        base_record_sha256: digest(&base.record).unwrap(),
        polynomial_sha256: polynomial.digest().unwrap(),
        factor_base: Arc::new(FactorBase::construct(polynomial, 100000).unwrap()),
        collection: serde_json::from_value(v["collection"].clone()).unwrap(),
        limits: Limits {
            max_nodes: 256,
            max_depth: 12,
            rows_per_node: 1,
        },
    };
    runtime::atomic_json(&directory.join("forest.json"), &plan).unwrap();
}
fn seed(forest: &mut Forest) {
    for node in vector()["nodes"].as_array().unwrap() {
        let column: Column = serde_json::from_value(node["column"].clone()).unwrap();
        let (side, p, r) = ideal(&column).unwrap();
        let job = forest.search.collector.job(side, p, r).unwrap().unwrap();
        let dir = forest.search.register(&column).unwrap().unwrap();
        let row = serde_json::from_value(node["row"].clone()).unwrap();
        forest
            .search
            .collector
            .seed_test_journal(&dir, &job, &[row])
            .unwrap();
    }
}
#[test]
fn unknown_initial_factors_resolve_through_shared_journals_and_verify_actual_field_image() {
    let dir = directory();
    let ctl = control();
    let base = Arc::new(assumed_base());
    prepare(&base, &dir);
    // A full global job budget must still allow resolving registered ideals.
    let path = dir.join("forest.json");
    let mut plan: ForestPlan = crate::sieve::read(&path).unwrap();
    plan.limits.max_nodes = 21;
    runtime::atomic_json(&path, &plan).unwrap();
    let mut forest = Forest::open(base, &dir, &ctl).unwrap();
    seed(&mut forest);
    assert!(!forest.has_capacity());
    assert!(Forest::open(Arc::new(assumed_base()), &dir, &ctl).is_err());
    drop(forest);
    let lift = [BigInt::from(92992), BigInt::from(72097)];
    assert!(workspace_lift(assumed_base(), None, &lift, &ctl)
        .unwrap()
        .is_none());
    let value = workspace_lift(assumed_base(), Some(&dir), &lift, &ctl)
        .unwrap()
        .unwrap();
    let path = dir.join("extension.json");
    let bytes = fs::read(&path).unwrap();
    let proof: Proof = serde_json::from_slice(&bytes).unwrap();
    assert!(proof.steps.len() > 1);
    replay(&assumed_base(), &proof, &ctl).unwrap();
    assert_eq!(
        workspace_lift(assumed_base(), Some(&dir), &lift, &ctl).unwrap(),
        Some(value)
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let mut bad: Proof = serde_json::from_slice(&bytes).unwrap();
    bad.steps[0].logarithm.push('0');
    runtime::atomic_json(&path, &bad).unwrap();
    assert!(Forest::open(Arc::new(assumed_base()), &dir, &ctl).is_err());
    cleanup(&dir);
}
#[test]
fn stopped_updates_require_reopen_and_changed_plan_or_roster_is_refused() {
    let dir = directory();
    let ctl = control();
    let base = Arc::new(assumed_base());
    prepare(&base, &dir);
    let mut forest = Forest::open(base, &dir, &ctl).unwrap();
    seed(&mut forest);
    let target: Column = serde_json::from_value(vector()["target"].clone()).unwrap();
    let stopped = linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    assert!(forest.resolve(&[target], &stopped).is_err());
    assert!(forest.check().is_err());
    assert!(!dir.join("extension.json").exists());
    drop(forest);
    let reopened = Forest::open(Arc::new(assumed_base()), &dir, &ctl).unwrap();
    reopened.check().unwrap();
    drop(reopened);
    let path = dir.join("nodes.json");
    let bytes = fs::read(&path).unwrap();
    let mut roster: Roster = serde_json::from_slice(&bytes).unwrap();
    roster.plan_sha256 = "0".repeat(64);
    runtime::atomic_json(&path, &roster).unwrap();
    assert!(Forest::open(Arc::new(assumed_base()), &dir, &ctl).is_err());
    fs::write(path, bytes).unwrap();
    let path = dir.join("forest.json");
    let mut plan: ForestPlan = crate::sieve::read(&path).unwrap();
    plan.base_record_sha256 = "0".repeat(64);
    runtime::atomic_json(&path, &plan).unwrap();
    assert!(Forest::open(Arc::new(assumed_base()), &dir, &ctl).is_err());
    cleanup(&dir);
}

#[test]
fn actual_curve_generator_and_target_answers_recover_with_zero_trials() {
    let dir = directory();
    let ctl = control();
    prepare(&assumed_base(), &dir);
    workspace_cached_curve(assumed_base(), &dir, &ctl).unwrap();
    assert!(dir.join("field-results/generator.json").exists());
    // Reopening with another runtime still uses the same self-contained answers.
    workspace_cached_curve(assumed_base(), &dir, &ctl).unwrap();
    cleanup(&dir);
}

#[test]
fn zero_node_forest_keeps_certified_cache_without_descent_jobs() {
    let dir = directory();
    let ctl = control();
    prepare(&assumed_base(), &dir);
    let path = dir.join("forest.json");
    let mut plan: ForestPlan = crate::sieve::read(&path).unwrap();
    plan.limits.max_nodes = 0;
    runtime::atomic_json(&path, &plan).unwrap();
    let mut forest = Forest::open(Arc::new(assumed_base()), &dir, &ctl).unwrap();
    assert!(!forest.has_capacity());
    let target: Column = serde_json::from_value(vector()["target"].clone()).unwrap();
    assert!(!forest.resolve(&[target], &ctl).unwrap());
    assert!(!dir.join("nodes.json").exists());
    drop(forest);
    workspace_cached_curve(assumed_base(), &dir, &ctl).unwrap();
    assert!(dir.join("field-results/generator.json").exists());
    workspace_cached_curve(assumed_base(), &dir, &ctl).unwrap();
    cleanup(&dir);
}
