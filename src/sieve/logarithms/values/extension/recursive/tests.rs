use super::*;

#[derive(Deserialize)]
struct Value {
    column: Column,
    logarithm: String,
}
#[derive(Deserialize)]
struct NodeVector {
    column: Column,
    logarithm: String,
    row: relations::Row,
}
#[derive(Deserialize)]
struct Vector {
    factor_base_bound: u32,
    collection: Config,
    target: Column,
    logarithm: String,
    known: Vec<Value>,
    nodes: Vec<NodeVector>,
}
fn vector() -> Vector {
    serde_json::from_str(include_str!(
        "../../../../../../fixtures/sieve-recursive-descent-ss36.json"
    ))
    .unwrap()
}
fn control() -> linear::Control {
    linear::Control::new(
        Instant::now() + Duration::from_secs(180),
        Arc::new(AtomicBool::new(false)),
    )
}
fn plan(v: &Vector) -> Plan {
    let polynomial = crate::sieve::polynomial::Certificate::for_curve("ss-36").unwrap();
    Plan {
        schema: PLAN.into(),
        base_record_sha256: "0".repeat(64),
        polynomial_sha256: polynomial.digest().unwrap(),
        target: v.target.clone(),
        factor_base: Arc::new(FactorBase::construct(polynomial, v.factor_base_bound).unwrap()),
        collection: v.collection.clone(),
        max_nodes: 64,
        max_depth: 12,
        rows_per_node: 1,
    }
}
fn search(plan: &Plan, directory: &Path, _control: &linear::Control) -> Search {
    let unit: units::Certificate = serde_json::from_str(include_str!(
        "../../../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let normalizer = equation::Normalizer::new(unit.into()).unwrap();
    let modulus = &normalizer.units.order;
    let logs = vector()
        .known
        .into_iter()
        .map(|v| {
            (
                v.column,
                crate::sieve::number(&v.logarithm, modulus).unwrap(),
            )
        })
        .collect();
    let collector = Collector::new(plan.factor_base.clone(), &plan.collection).unwrap();
    Search {
        limits: plan.limits(),
        directory: directory.into(),
        roster: roster(directory, plan, &collector).unwrap(),
        collector,
        normalizer,
        logs,
        sources: Vec::new(),
        failed: BTreeSet::new(),
    }
}
fn directory() -> PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ecdlp-recursive-{}-{nonce}", std::process::id()))
}
fn cleanup(path: PathBuf) {
    let resolved = fs::canonicalize(path).unwrap();
    assert_eq!(
        resolved.parent(),
        Some(fs::canonicalize(std::env::temp_dir()).unwrap().as_path())
    );
    assert!(resolved
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("ecdlp-recursive-"));
    fs::remove_dir_all(resolved).unwrap();
}
fn seed(search: &mut Search, v: &Vector) {
    // Write the target first, as production registration does. The fixture
    // supplies original checked relation witnesses and assumed frontier logs;
    // it deliberately does not impersonate a certified runtime precomputation.
    search.register(&v.target).unwrap().unwrap();
    for node in &v.nodes {
        let (side, p, r) = ideal(&node.column).unwrap();
        let job = search.collector.job(side, p, r).unwrap().unwrap();
        let directory = search.register(&node.column).unwrap().unwrap();
        search
            .collector
            .seed_test_journal(&directory, &job, std::slice::from_ref(&node.row))
            .unwrap();
    }
}
#[test]
fn real_seven_level_search_recovers_all_values_and_replays_relocated_journals() {
    let v = vector();
    let plan = plan(&v);
    let dir = directory();
    let ctl = control();
    let mut state = search(&plan, &dir, &ctl);
    seed(&mut state, &v);
    let expected = crate::sieve::number(&v.logarithm, &state.normalizer.units.order).unwrap();
    // A failure near the depth cap must not poison a later shallower attempt.
    assert!(state
        .resolve(&v.target, plan.max_depth, &ctl)
        .unwrap()
        .is_none());
    assert_eq!(
        state.resolve(&v.target, 1, &ctl).unwrap(),
        Some(expected.clone())
    );
    // Four independently solved jobs in the original campaign belonged to an
    // abandoned branch; the target's selected relation subtree needs only 17.
    assert_eq!(state.sources.len(), 17);
    for node in &v.nodes {
        assert_eq!(
            state
                .resolve(&node.column, 1, &ctl)
                .unwrap()
                .unwrap()
                .to_str_radix(16),
            node.logarithm
        );
    }
    assert_eq!(state.sources.len(), 21);
    for node in &v.nodes {
        assert_eq!(state.logs[&node.column].to_str_radix(16), node.logarithm);
    }
    let before = state
        .sources
        .iter()
        .map(|s| digest(s).unwrap())
        .collect::<Vec<_>>();
    let cached = state.sources.len();
    assert_eq!(
        state.resolve(&v.target, 1, &ctl).unwrap(),
        Some(expected.clone())
    );
    assert_eq!(state.sources.len(), cached);
    drop(state);
    let moved = directory();
    let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    assert_eq!(
        fs::canonicalize(&dir).unwrap().parent(),
        Some(temp.as_path())
    );
    assert_eq!(fs::canonicalize(moved.parent().unwrap()).unwrap(), temp);
    assert!(moved
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("ecdlp-recursive-"));
    fs::rename(&dir, &moved).unwrap();
    let mut resumed = search(&plan, &moved, &ctl);
    assert_eq!(resumed.resolve(&v.target, 1, &ctl).unwrap(), Some(expected));
    for node in &v.nodes {
        resumed.resolve(&node.column, 1, &ctl).unwrap().unwrap();
    }
    assert_eq!(
        resumed
            .sources
            .iter()
            .map(|s| digest(s).unwrap())
            .collect::<Vec<_>>(),
        before
    );
    cleanup(moved);
}
#[test]
fn limits_cancellation_and_unknown_unit_leave_target_unresolved() {
    let v = vector();
    let mut plan = plan(&v);
    let dir = directory();
    let ctl = control();
    let mut state = search(&plan, &dir, &ctl);
    seed(&mut state, &v);
    drop(state);
    plan.max_depth = 1;
    // Plan digest is immutable. This is a distinct test plan using the same
    // mathematical journals, not a public resume that changes saved limits.
    let update_roster = |plan: &Plan| {
        let mut roster: Roster = crate::sieve::read(&dir.join("nodes.json")).unwrap();
        roster.plan_sha256 = digest(plan).unwrap();
        runtime::atomic_json(&dir.join("nodes.json"), &roster).unwrap();
    };
    update_roster(&plan);
    let mut state = search(&plan, &dir, &ctl);
    assert!(state.resolve(&v.target, 1, &ctl).unwrap().is_none());
    assert!(state.sources.is_empty());
    drop(state);
    plan.max_depth = 12;
    update_roster(&plan);
    let mut state = search(&plan, &dir, &ctl);
    let unit = state.logs.remove(&Column::QuadraticUnit {}).unwrap();
    assert!(state.resolve(&v.target, 1, &ctl).unwrap().is_none());
    assert!(!state.logs.contains_key(&v.target));
    // New certified knowledge invalidates failed dependency decisions.
    state.logs.insert(Column::QuadraticUnit {}, unit);
    assert!(state.resolve(&v.target, 1, &ctl).unwrap().is_some());
    drop(state);
    let stopped = linear::Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    let mut state = search(&plan, &dir, &stopped);
    assert!(state.resolve(&v.target, 1, &stopped).is_err());
    assert!(state.sources.is_empty());
    cleanup(dir);

    let dir = directory();
    plan.max_nodes = 1;
    let mut state = search(&plan, &dir, &ctl);
    let root = v.nodes.iter().find(|n| n.column == v.target).unwrap();
    seed(
        &mut state,
        &Vector {
            nodes: vec![NodeVector {
                column: root.column.clone(),
                logarithm: root.logarithm.clone(),
                row: root.row.clone(),
            }],
            ..vector()
        },
    );
    assert!(state.resolve(&v.target, 1, &ctl).unwrap().is_none());
    assert_eq!(state.roster.nodes.len(), 1);
    assert!(state.sources.is_empty());
    cleanup(dir);
}
#[test]
fn roster_rejects_changes_unregistered_jobs_and_increasing_nodes() {
    let v = vector();
    let plan = plan(&v);
    let dir = directory();
    let ctl = control();
    let mut state = search(&plan, &dir, &ctl);
    seed(&mut state, &v);
    let path = dir.join("nodes.json");
    let original = fs::read(&path).unwrap();
    state.roster.nodes.swap(0, 1);
    runtime::atomic_json(&path, &state.roster).unwrap();
    assert!(roster(&dir, &plan, &state.collector).is_err());
    fs::write(&path, &original).unwrap();
    state.roster = crate::sieve::read(&path).unwrap();
    state.roster.nodes[1].id = "0".repeat(64);
    runtime::atomic_json(&path, &state.roster).unwrap();
    assert!(roster(&dir, &plan, &state.collector).is_err());
    fs::write(&path, &original).unwrap();
    let mut smaller_plan = plan.clone();
    state.roster = crate::sieve::read(&path).unwrap();
    smaller_plan.target = state.roster.nodes[1].column.clone();
    state.roster.nodes.swap(0, 1);
    state.roster.plan_sha256 = digest(&smaller_plan).unwrap();
    runtime::atomic_json(&path, &state.roster).unwrap();
    assert!(roster(&dir, &smaller_plan, &state.collector).is_err());
    fs::write(&path, &original).unwrap();
    fs::create_dir(dir.join("jobs").join("unregistered")).unwrap();
    assert!(roster(&dir, &plan, &state.collector).is_err());
    cleanup(dir);
}
