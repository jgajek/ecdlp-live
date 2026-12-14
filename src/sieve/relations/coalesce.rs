//! Rewitness verified two-sided rows on a common physical-coordinate grid.
//! Original collection manifests are NOT retained as provenance. The ordinary
//! source verifier must check the derived snapshots before publication.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Serialize, Default)]
pub(in crate::sieve) struct Stats {
    pub input_sources: usize,
    pub input_source_rows: usize,
    pub input_supplied_terms: usize,
    pub duplicate_physical_rows: usize,
    pub retained_source_rows: usize,
    pub retained_supplied_terms: usize,
    pub output_sources: usize,
}
struct Group {
    bytes: Vec<u8>,
    proof: VerifiedBase,
    manifest: Manifest,
    rows: BTreeMap<(u32, i32), Row>,
}
#[derive(Default)]
pub(in crate::sieve) struct Coalescer {
    groups: Vec<Group>,
    hashes: BTreeMap<[u8; 32], Vec<usize>>,
    minimum_bytes: u64,
    stats: Stats,
}

impl Coalescer {
    pub fn new() -> Self {
        Self {
            groups: Vec::new(),
            hashes: BTreeMap::new(),
            minimum_bytes: 0,
            stats: Stats::default(),
        }
    }
    pub fn push(&mut self, mut source: Snapshot) -> Result<()> {
        source.bounds()?;
        source.manifest.require_two_sided()?;
        self.stats.input_sources += 1;
        self.stats.input_source_rows += source.rows.len();
        self.stats.input_supplied_terms += source
            .rows
            .iter()
            .map(|r| r.powers.iter().map(Vec::len).sum::<usize>() + 2)
            .sum::<usize>();
        if self.stats.input_source_rows > super::super::MAX_RELATION_ROWS
            || self.stats.input_supplied_terms > super::super::MAX_RELATION_TERMS
        {
            return Err("coalescing input row or term budget exceeded before deduplication".into());
        }
        let bytes = serde_json::to_vec(source.manifest.base())?;
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        // Hashes locate candidates; exact canonical base bytes decide equality.
        let existing = self.hashes.get(&hash).and_then(|ids| {
            ids.iter()
                .find(|&&i| self.groups[i].bytes == bytes)
                .copied()
        });
        let index = if let Some(index) = existing {
            index
        } else {
            if self.groups.len() == 4096 {
                return Err("coalescing output base/source budget exceeded".into());
            }
            self.minimum_bytes += bytes.len() as u64;
            if self.minimum_bytes > super::super::MAX_LOG_BYTES {
                return Err("coalesced source exceeds 256 MiB".into());
            }
            let proof = VerifiedBase::new(source.manifest.base().clone())?;
            let index = self.groups.len();
            self.hashes.entry(hash).or_default().push(index);
            self.groups.push(Group {
                bytes,
                proof,
                manifest: source.manifest.clone(),
                rows: BTreeMap::new(),
            });
            index
        };
        let group = &mut self.groups[index];
        if source.manifest.has_quadratic_exceptions() {
            group.manifest.quadratic_exceptions = source.manifest.quadratic_exceptions;
        }
        // Equal bytes permit rebinding to the exact object covered by the proof.
        source.manifest.rebind(group.manifest.base().clone());
        group.proof.verify(&source)?;
        // Promotion only widens a verified sampling allowance, never supplies
        // a factor or log. The row verifier will check the derived plan again.
        if let Some(incoming) = &source.manifest.large_primes {
            match &mut group.manifest.large_primes {
                Some(plan) => {
                    plan.bound = plan.bound.max(incoming.bound);
                    plan.max_per_side = plan.max_per_side.max(incoming.max_per_side);
                    plan.cofactor_work = plan.cofactor_work.max(incoming.cofactor_work);
                }
                plan => *plan = Some(incoming.clone()),
            }
        }
        for mut row in source.rows {
            // Grid indexes describe the original search, not mathematical row
            // content. Discard them only AFTER verifying the original position.
            row.index = 0;
            let key = (row.b, row.a);
            if let Some(previous) = group.rows.get(&key) {
                if previous != &row {
                    return Err("conflicting verified rows at the same physical position".into());
                }
                self.stats.duplicate_physical_rows += 1;
            } else {
                self.minimum_bytes += serde_json::to_vec(&row)?.len() as u64;
                if self.minimum_bytes > super::super::MAX_LOG_BYTES {
                    return Err("coalesced source exceeds 256 MiB".into());
                }
                group.rows.insert(key, row);
            }
        }
        Ok(())
    }
    pub fn finish(mut self) -> (Vec<Snapshot>, Stats) {
        let mut sources = Vec::new();
        for mut group in self.groups {
            group.manifest.radius = group
                .rows
                .keys()
                .map(|&(_, a)| a.unsigned_abs())
                .max()
                .unwrap_or(1)
                .max(1);
            group.manifest.b_max = group.rows.keys().map(|&(b, _)| b).max().unwrap_or(1);
            group.manifest.b_min = None;
            group.manifest.special_q = None;
            group.manifest.quadratic_root = false;
            group.manifest.cofactor_seed = None;
            group.manifest.method = if group.manifest.large_primes.is_some() {
                LARGE_METHOD
            } else {
                METHOD
            }
            .into();
            let width = group.manifest.width();
            let radius = i64::from(group.manifest.radius);
            let rows: Vec<_> = group
                .rows
                .into_values()
                .map(|mut row| {
                    row.index = u64::from(row.b - 1) * width + (i64::from(row.a) + radius) as u64;
                    row
                })
                .collect();
            self.stats.retained_source_rows += rows.len();
            self.stats.retained_supplied_terms += rows
                .iter()
                .map(|r| r.powers.iter().map(Vec::len).sum::<usize>() + 2)
                .sum::<usize>();
            sources.push(Snapshot {
                manifest: group.manifest,
                rows,
            });
        }
        self.stats.output_sources = sources.len();
        (sources, self.stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn original() -> Snapshot {
        let manifest = super::super::tests::job("ss-36", 10000);
        let ctx = Context::new(&manifest).unwrap();
        let rows = super::super::tests::rows(&manifest, &ctx)
            .into_iter()
            .take(16)
            .collect();
        Snapshot { manifest, rows }
    }
    #[test]
    fn physical_rows_deduplicate_across_grids_and_promoted_plans_and_are_reverified() {
        let source = original();
        assert_eq!(source.rows.len(), 16);
        let mut first = source.clone();
        first.rows.truncate(8);
        let mut second = source.clone();
        second.manifest.radius = 64;
        second.manifest.b_max = 64;
        second.manifest.method = LARGE_METHOD.into();
        second.manifest.large_primes = Some(LargePrimePlan {
            bound: 100000,
            max_per_side: 1,
            cofactor_work: 17,
        });
        for row in &mut second.rows {
            row.index = u64::from(row.b - 1) * 129 + (i64::from(row.a) + 64) as u64;
        }
        second.verify().unwrap();
        let before = serde_json::to_vec(&source).unwrap();
        let mut merged = Coalescer::new();
        merged.push(first).unwrap();
        merged.push(second).unwrap();
        let (result, stats) = merged.finish();
        assert_eq!(
            (
                stats.input_sources,
                stats.input_source_rows,
                stats.duplicate_physical_rows,
                stats.retained_source_rows,
                stats.output_sources
            ),
            (2, 24, 8, 16, 1)
        );
        let combined = &result[0];
        combined.verify().unwrap();
        assert_eq!(combined.manifest.method, LARGE_METHOD);
        assert_eq!(
            combined.manifest.large_primes.as_ref().unwrap().bound,
            100000
        );
        assert!(combined.manifest.special_q.is_none());
        assert!(!combined.manifest.quadratic_root);
        assert!(combined.rows.windows(2).all(|r| r[0].index < r[1].index));
        let normalize = |rows: &[Row]| {
            rows.iter()
                .cloned()
                .map(|mut r| {
                    r.index = 0;
                    r
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(normalize(&combined.rows), normalize(&source.rows));
        assert_eq!(serde_json::to_vec(&source).unwrap(), before);
        let mut again = Coalescer::new();
        again.push(combined.clone()).unwrap();
        assert_eq!(
            serde_json::to_vec(&again.finish().0).unwrap(),
            serde_json::to_vec(&result).unwrap()
        );
    }
    #[test]
    fn invalid_original_positions_and_duplicate_math_are_never_laundered() {
        let source = original();
        for kind in 0..3 {
            let mut bad = source.clone();
            match kind {
                0 => bad.rows[0].index += 1,
                1 => bad.rows[0].forms[0] = "0".into(),
                _ => bad.rows[0].full_maps[1][0] = "0".into(),
            }
            let mut merged = Coalescer::new();
            merged.push(source.clone()).unwrap();
            assert!(merged.push(bad).is_err());
        }
    }
    #[test]
    fn distinct_exact_bases_keep_separate_groups_in_first_use_order() {
        let first = original();
        let mut second = first.clone();
        second.manifest.rebind(Arc::new(
            FactorBase::construct(first.manifest.polynomial().clone(), 10001).unwrap(),
        ));
        second.verify().unwrap();
        let mut merged = Coalescer::new();
        merged.push(second).unwrap();
        merged.push(first).unwrap();
        let (sources, stats) = merged.finish();
        assert_eq!((sources.len(), stats.duplicate_physical_rows), (2, 0));
        assert_eq!(
            (
                sources[0].manifest.base().bound(),
                sources[1].manifest.base().bound()
            ),
            (10001, 10000)
        );
        for source in sources {
            source.verify().unwrap();
        }
    }
}
