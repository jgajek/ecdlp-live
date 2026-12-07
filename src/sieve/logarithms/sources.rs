//! Bounded, self-contained aggregation of independent relation collections.
use super::*;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

const SCHEMA: &str = "ecdlp-participant/sieve-relation-sources/v1";
const MAX_SOURCES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RowRef {
    pub source: usize,
    pub row: usize,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Provenance {
    pub source_sha256: Vec<String>,
    pub equation_sources: Vec<RowRef>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Aggregate {
    schema: String,
    sources: Vec<Snapshot>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Data {
    Single(Box<Snapshot>),
    Multiple(Aggregate),
}
#[derive(Serialize)]
struct AggregateRef<'a> {
    schema: &'static str,
    sources: &'a [Snapshot],
}
pub(super) fn digest(sources: &[Snapshot], multiple: bool) -> Result<String> {
    if !multiple {
        return sources.first().ok_or("missing logarithm source")?.digest();
    }
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(
        &AggregateRef {
            schema: SCHEMA,
            sources,
        },
    )?)))
}
impl Data {
    fn sources(&self) -> &[Snapshot] {
        match self {
            Self::Single(source) => std::slice::from_ref(source.as_ref()),
            Self::Multiple(bundle) => &bundle.sources,
        }
    }
    pub(super) fn verify(&self) -> Result<()> {
        let sources = self.sources();
        if let Self::Multiple(bundle) = self {
            if bundle.schema != SCHEMA || !(2..=MAX_SOURCES).contains(&sources.len()) {
                return Err("invalid aggregate relation schema or source count".into());
            }
        }
        // Check total dimensions before expensive arithmetic replay. Single-source
        // limits are unchanged; multiple inputs share these limits, not multiply them.
        let rows: usize = sources.iter().map(|s| s.rows.len()).sum();
        let terms: usize = sources
            .iter()
            .flat_map(|s| &s.rows)
            .map(|r| r.powers.iter().map(Vec::len).sum::<usize>() + 2)
            .sum();
        if rows > 100000
            || terms > 1000000
            || serde_json::to_vec(self)?.len() as u64 > crate::sieve::MAX_BYTES
        {
            return Err("aggregate relation byte, row or term budget exceeded".into());
        }
        for source in sources {
            source.verify()?;
        }
        Ok(())
    }
    pub(super) fn construct(&self, proof: units::Witness) -> Result<(System, Context)> {
        match self {
            Self::Single(source) => super::construct(source, proof),
            Self::Multiple(bundle) => super::construct_many(&bundle.sources, proof, true),
        }
    }
    pub(super) fn from_inputs(journals: &[PathBuf], snapshots: &[PathBuf]) -> Result<Self> {
        if !(1..=MAX_SOURCES).contains(&(journals.len() + snapshots.len())) {
            return Err("logarithm construction requires 1–64 relation sources".into());
        }
        let mut sources = Vec::new();
        let mut bytes = 0u64;
        for (is_snapshot, path) in journals
            .iter()
            .map(|p| (false, p))
            .chain(snapshots.iter().map(|p| (true, p)))
        {
            let source: Snapshot = if is_snapshot {
                crate::sieve::read(path)?
            } else {
                relations::snapshot(path)?
            };
            bytes += serde_json::to_vec(&source)?.len() as u64;
            if bytes > crate::sieve::MAX_BYTES {
                return Err("aggregate relation source payload exceeds 64 MiB".into());
            }
            sources.push(source);
        }
        // Input order is retained as explicit provenance. Exact equations, rather
        // than hashes, determine duplicate collection progress.
        let data = if sources.len() == 1 {
            Self::Single(Box::new(sources.remove(0)))
        } else {
            Self::Multiple(Aggregate {
                schema: SCHEMA.into(),
                sources,
            })
        };
        data.verify()?;
        Ok(data)
    }
}
