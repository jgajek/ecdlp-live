use super::*;
fn source() -> Snapshot {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/sieve-relations-legacy.json"
    ))
    .unwrap();
    let bytes = hex::decode(fixture["journal_hex"].as_str().unwrap()).unwrap();
    let size = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    let frame: serde_json::Value = serde_json::from_slice(&bytes[44..44 + size]).unwrap();
    Snapshot {
        manifest: serde_json::from_value(fixture["manifest"].clone()).unwrap(),
        rows: serde_json::from_value(frame["rows"].clone()).unwrap(),
    }
}
#[test]
fn shared_roundtrip_preserves_logical_sources_and_immutable_base_proofs() {
    let source = source();
    source.verify().unwrap();
    let mut builder = Builder::new();
    builder.push(source.clone()).unwrap();
    builder.push(source.clone()).unwrap();
    let bundle = builder.finish();
    bundle.verify().unwrap();
    assert_eq!(bundle.bases.len(), 1);
    assert!(Arc::ptr_eq(
        bundle.sources[0].manifest.base(),
        bundle.sources[1].manifest.base()
    ));
    let raw = serde_json::to_vec(&bundle).unwrap();
    let restored: Bundle = serde_json::from_slice(&raw).unwrap();
    restored.verify().unwrap();
    assert!(Arc::ptr_eq(
        restored.sources[0].manifest.base(),
        restored.sources[1].manifest.base()
    ));
    for s in &restored.sources {
        assert_eq!(s.digest().unwrap(), source.digest().unwrap());
    }
    let proof = VerifiedBase::new(source.manifest.base().clone()).unwrap();
    proof.verify(&source).unwrap();
    let mut other = source.clone();
    other
        .manifest
        .rebind(Arc::new(source.manifest.base().as_ref().clone()));
    assert!(proof.verify(&other).is_err());
    let values = vec!["escaped\nstring".repeat(100); 1000];
    assert_eq!(
        relations::json_digest(&values).unwrap(),
        hex::encode(Sha256::digest(serde_json::to_vec(&values).unwrap()))
    );
}
#[test]
fn exact_pool_equality_rejects_duplicates_unused_reordered_and_invalid_references() {
    let original = source();
    let mut other = original.clone();
    let base = FactorBase::construct(
        original.manifest.base().polynomial().clone(),
        original.manifest.base().bound() + 1,
    )
    .unwrap();
    other.manifest.rebind(Arc::new(base));
    other.verify().unwrap();
    let mut builder = Builder::new();
    builder.push(original.clone()).unwrap();
    let bytes = serde_json::to_vec(other.manifest.base()).unwrap();
    let hash = hex::encode(Sha256::digest(&bytes));
    // Simulate a hash collision in the candidate index; byte comparison must
    // retain the distinct mathematical base rather than reuse the wrong proof.
    builder.hashes.insert(hash, vec![0]);
    builder.push(other).unwrap();
    let bundle = builder.finish();
    assert_eq!(bundle.bases.len(), 2);
    bundle.verify().unwrap();
    let value = serde_json::to_value(&bundle).unwrap();
    let mut duplicate = value.clone();
    duplicate["factor_bases"][1] = duplicate["factor_bases"][0].clone();
    assert!(serde_json::from_value::<Bundle>(duplicate)
        .unwrap()
        .verify()
        .is_err());
    let mut invalid = value.clone();
    invalid["sources"][0]["manifest"]["factor_base"] = 2.into();
    assert!(serde_json::from_value::<Bundle>(invalid).is_err());
    let mut unused = value.clone();
    unused["sources"][1]["manifest"]["factor_base"] = 0.into();
    assert!(serde_json::from_value::<Bundle>(unused)
        .unwrap()
        .verify()
        .is_err());
    let mut reordered = value;
    reordered["sources"].as_array_mut().unwrap().swap(0, 1);
    assert!(serde_json::from_value::<Bundle>(reordered)
        .unwrap()
        .verify()
        .is_err());
}
#[test]
fn compact_source_count_budget_is_independent_of_repeated_base_storage() {
    let mut source = source();
    source.rows.truncate(1);
    let mut builder = Builder::new();
    for _ in 0..MAX_SOURCES {
        builder.push(source.clone()).unwrap();
    }
    assert!(builder.push(source).is_err());
    let bundle = builder.finish();
    assert_eq!(bundle.bases.len(), 1);
    assert_eq!(bundle.sources.len(), MAX_SOURCES);
    check_size(&bundle).unwrap();
}
