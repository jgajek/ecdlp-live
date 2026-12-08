use super::*;
use std::collections::BTreeSet;
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let mut r = [0; 16];
        getrandom::getrandom(&mut r).unwrap();
        let p = std::env::temp_dir().join(format!("ecdlp-stream-test-{}", hex::encode(r)));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}
fn control() -> Control {
    Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(false)),
    )
}
fn limits() -> Limits {
    Limits {
        rows: 10000,
        terms: 100000,
        columns: 1000,
        spool_bytes: 64 * 1024 * 1024,
    }
}
#[test]
fn expired_or_cancelled_filter_setup_does_not_reset_unit_budgets_or_create_a_spool() {
    let temp = Temp::new();
    let proof: units::Witness = serde_json::from_str(include_str!(
        "../../../../fixtures/sieve-unit-maps-ss-36.json"
    ))
    .unwrap();
    let stopped = Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(true)),
    );
    let expired = Control::new(Instant::now(), Arc::new(AtomicBool::new(false)));
    for c in [stopped, expired] {
        let message = match Filter::new(proof.clone(), &temp.0, limits(), 100, &c) {
            Ok(_) => panic!("filter setup reset the caller's budget"),
            Err(error) => error.to_string(),
        };
        assert!(message.contains("stopped before a verified result"));
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }
}
// Graph tests treat payloads as opaque; CLI tests supply actual proved rows.
fn row() -> relations::Row {
    serde_json::from_value(serde_json::json!({"index":0,"a":1,"b":1,"forms":["1","1"],"powers":[[],[]],"quartic_two_exponent":0,"quadratic_denominator_exponent":0,"full_maps":[[],[]]})).unwrap()
}
fn key(columns: &[usize], right: usize) -> equation::Key {
    let terms = columns
        .iter()
        .map(|&i| {
            (
                Column::Ideal {
                    side: 0,
                    prime: 101 + 2 * i as u64,
                    root: 1,
                },
                "1".into(),
            )
        })
        .collect();
    equation::Key {
        terms,
        right: format!("{right:x}"),
    }
}
fn slow(keys: &[equation::Key], bound: u32) -> Vec<bool> {
    let mut live = vec![true; keys.len()];
    loop {
        let mut degree: BTreeMap<Column, usize> = BTreeMap::new();
        for (key, &keep) in keys.iter().zip(&live) {
            if keep {
                for (c, _) in &key.terms {
                    if matches!(c,Column::Ideal{prime,..} if *prime>u64::from(bound)) {
                        *degree.entry(c.clone()).or_default() += 1;
                    }
                }
            }
        }
        let mut changed = false;
        for (i, key) in keys.iter().enumerate() {
            if live[i] && key.terms.iter().any(|(c, _)| degree.get(c) == Some(&1)) {
                live[i] = false;
                changed = true;
            }
        }
        if !changed {
            return live;
        }
    }
}
#[test]
fn csr_peeling_matches_independent_repeated_degree_scans_with_duplicates() {
    let temp = Temp::new();
    let mut seed = 42u64;
    for _ in 0..16 {
        let mut spool = spool::Spool::new(&temp.0, limits().spool_bytes).unwrap();
        let mut graph = graph::Graph::new();
        let mut keys = Vec::new();
        for i in 0..80 {
            let mut cols = BTreeSet::new();
            for _ in 0..(i % 5) {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                cols.insert((seed % 25) as usize);
            }
            let cols: Vec<_> = cols.into_iter().collect();
            let key = key(&cols, i);
            graph
                .add(&mut spool, key.clone(), 0, &row(), 111, &limits())
                .unwrap();
            keys.push(key.clone());
            if i % 3 == 0 {
                graph
                    .add(&mut spool, key, 1, &row(), 111, &limits())
                    .unwrap();
            }
        }
        assert_eq!(graph.records.len(), 80);
        assert_eq!(graph.duplicates, 27);
        assert_eq!(graph.peel(&control()).unwrap(), slow(&keys, 111));
    }
}

#[test]
fn sparse_graph_crosses_legacy_row_and_column_caps_before_retaining_a_small_core() {
    let temp = Temp::new();
    let mut budget = limits();
    budget.rows = 120001;
    budget.columns = 120000;
    budget.terms = 1000000;
    budget.spool_bytes = 256 * 1024 * 1024;
    let mut spool = spool::Spool::new(&temp.0, budget.spool_bytes).unwrap();
    let mut graph = graph::Graph::new();
    for i in 0..120000 {
        graph
            .add(&mut spool, key(&[i], i), 0, &row(), 2, &budget)
            .unwrap();
    }
    let protected = equation::Key {
        terms: vec![(Column::QuadraticUnit {}, "1".into())],
        right: "0".into(),
    };
    graph
        .add(&mut spool, protected, 0, &row(), 2, &budget)
        .unwrap();
    assert_eq!(graph.columns(), 120000);
    assert_eq!(graph.records.len(), 120001);
    let live = graph.peel(&control()).unwrap();
    assert!(live[120000]);
    assert_eq!(live.into_iter().filter(|v| *v).count(), 1);
}
#[test]
fn hash_collisions_compare_complete_equations_including_rhs_and_coefficients() {
    let temp = Temp::new();
    let mut spool = spool::Spool::new(&temp.0, limits().spool_bytes).unwrap();
    let mut graph = graph::Graph::new();
    let a = key(&[1, 2], 0);
    let mut b = a.clone();
    b.right = "1".into();
    let mut c = a.clone();
    c.terms[1].1 = "2".into();
    for key in [a.clone(), b, c, a.clone()] {
        graph
            .add_hashed(&mut spool, key, 0, &row(), 2, &limits(), [0; 32])
            .unwrap();
    }
    assert_eq!(graph.records.len(), 3);
    assert_eq!(graph.duplicates, 1);
    assert_eq!(graph.peel(&control()).unwrap(), [true, true, true]);
    let cancelled = Control::new(
        Instant::now() + Duration::from_secs(60),
        Arc::new(AtomicBool::new(true)),
    );
    assert!(graph.peel(&cancelled).is_err());
    let mut tiny = limits();
    tiny.columns = 1;
    assert!(graph::Graph::new()
        .add(&mut spool, a, 0, &row(), 2, &tiny)
        .is_err());
}
#[test]
fn spool_recomputed_disk_checksums_do_not_replace_trusted_records_and_cleanup_is_owned() {
    use std::io::{Read, Seek, SeekFrom, Write};
    let temp = Temp::new();
    let unrelated = temp.0.join("keep");
    fs::write(&unrelated, b"untouched").unwrap();
    let path;
    {
        let mut spool = spool::Spool::new(&temp.0, 4096).unwrap();
        let meta = spool
            .append(&spool::Record {
                previous: None,
                key: key(&[1], 0),
                source: 0,
                row: row(),
            })
            .unwrap();
        spool.sync().unwrap();
        assert_eq!(spool.read(&meta).unwrap().source, 0);
        path = fs::read_dir(&temp.0)
            .unwrap()
            .map(|p| p.unwrap().path())
            .find(|p| p.extension().is_some_and(|s| s == "tmp"))
            .unwrap();
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let mut size = [0; 4];
        file.read_exact(&mut size).unwrap();
        let n = u32::from_le_bytes(size) as usize;
        let mut data = vec![0; n];
        file.read_exact(&mut data).unwrap();
        let location = data.windows(10).position(|w| w == b"\"source\":0").unwrap() + 9;
        data[location] = b'1';
        file.seek(SeekFrom::Start(4)).unwrap();
        file.write_all(&data).unwrap();
        file.write_all(&Sha256::digest(&data)).unwrap();
        file.sync_all().unwrap();
        assert!(spool.read(&meta).is_err());
    }
    assert!(!path.exists());
    assert_eq!(fs::read(&unrelated).unwrap(), b"untouched");
    fs::remove_file(unrelated).unwrap();
    let mut tiny = spool::Spool::new(&temp.0, 1).unwrap();
    assert!(tiny
        .append(&spool::Record {
            previous: None,
            key: key(&[], 0),
            source: 0,
            row: row()
        })
        .is_err());
}
