//! Bounded, self-contained aggregation of independent relation collections.
use super::*;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
mod shared;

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
    Shared(shared::Bundle),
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
    relations::json_digest(&AggregateRef {
        schema: SCHEMA,
        sources,
    })
}
impl Data {
    pub(super) fn into_sources(self) -> Vec<Snapshot> {
        match self {
            Self::Single(source) => vec![*source],
            Self::Multiple(bundle) => bundle.sources,
            Self::Shared(bundle) => bundle.into_sources(),
        }
    }
    pub(super) fn sources(&self) -> &[Snapshot] {
        match self {
            Self::Single(source) => std::slice::from_ref(source.as_ref()),
            Self::Multiple(bundle) => &bundle.sources,
            Self::Shared(bundle) => bundle.sources(),
        }
    }
    pub(super) fn check_bounds(&self) -> Result<()> {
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
        if rows > super::super::MAX_RELATION_ROWS || terms > super::super::MAX_RELATION_TERMS {
            return Err("aggregate relation byte, row or term budget exceeded".into());
        }
        if let Self::Shared(bundle) = self {
            shared::check_size(self)?;
            bundle.check_structure()?;
        } else {
            if serde_json::to_vec(self)?.len() as u64 > crate::sieve::MAX_LOG_BYTES {
                return Err("aggregate relation byte budget exceeded".into());
            }
        }
        Ok(())
    }
    pub(super) fn verify(&self) -> Result<()> {
        self.check_bounds()?;
        if let Self::Shared(bundle) = self {
            bundle.verify()?;
        } else {
            for source in self.sources() {
                source.verify()?;
            }
        }
        Ok(())
    }
    pub(super) fn verify_controlled(&self, control: &crate::sieve::linear::Control) -> Result<()> {
        control.check()?;
        self.check_bounds()?;
        if let Self::Shared(bundle) = self {
            bundle.verify_controlled(control)?;
        } else {
            for source in self.sources() {
                source.verify_controlled(control)?;
            }
        }
        control.check()
    }
    pub(super) fn construct_controlled(
        &self,
        proof: units::Witness,
        control: &crate::sieve::linear::Control,
    ) -> Result<(System, Context)> {
        let identity = if matches!(self, Self::Shared(_)) {
            Some(relations::json_digest(self)?)
        } else {
            None
        };
        super::construct_many_controlled(
            self.sources(),
            proof,
            !matches!(self, Self::Single(_)),
            identity,
            control,
        )
    }
    pub(super) fn construct(&self, proof: units::Witness) -> Result<(System, Context)> {
        match self {
            Self::Single(source) => super::construct(source, proof),
            Self::Multiple(bundle) => super::construct_many(&bundle.sources, proof, true, None),
            Self::Shared(bundle) => super::construct_many(
                bundle.sources(),
                proof,
                true,
                Some(relations::json_digest(self)?),
            ),
        }
    }
    pub(super) fn save(&self, path: &Path) -> Result<()> {
        match self {
            Self::Shared(_) => shared::save(path, self),
            _ => super::save(path, self),
        }
    }
    pub(super) fn from_selected(mut sources: Vec<Snapshot>, compact: bool) -> Result<Self> {
        let data = if compact {
            let mut builder = shared::Builder::new();
            for source in sources {
                builder.push(source)?;
            }
            Self::Shared(builder.finish())
        } else if sources.len() == 1 {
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
    pub(super) fn from_inputs(
        journals: &[PathBuf],
        snapshots: &[PathBuf],
        compact: bool,
        coalesce: bool,
    ) -> Result<(Self, Option<relations::coalesce::Stats>)> {
        if coalesce {
            if !compact {
                return Err("source coalescing requires --compact-sources".into());
            }
            if !(1..=100000).contains(&(journals.len() + snapshots.len())) {
                return Err("source coalescing requires 1–100000 input paths".into());
            }
            let mut combined = relations::coalesce::Coalescer::new();
            for (snapshot, path) in journals
                .iter()
                .map(|p| (false, p))
                .chain(snapshots.iter().map(|p| (true, p)))
            {
                if snapshot {
                    let input: Self = crate::sieve::read_log(path)?;
                    input.verify()?;
                    for source in input.into_sources() {
                        combined.push(source)?;
                    }
                } else {
                    combined.push(relations::snapshot(path)?)?;
                }
            }
            let (sources, stats) = combined.finish();
            return Ok((Self::from_selected(sources, true)?, Some(stats)));
        }
        let max = if compact {
            shared::MAX_SOURCES
        } else {
            MAX_SOURCES
        };
        if !(1..=max).contains(&(journals.len() + snapshots.len())) {
            return Err(format!("logarithm construction requires 1–{max} relation sources").into());
        }
        let mut sources = Vec::new();
        let mut bytes = 0u64;
        let mut pooled = shared::Builder::new();
        for (is_snapshot, path) in journals
            .iter()
            .map(|p| (false, p))
            .chain(snapshots.iter().map(|p| (true, p)))
        {
            if compact && is_snapshot {
                let input: Self = crate::sieve::read_log(path)?;
                input.verify()?;
                for source in input.into_sources() {
                    pooled.push(source)?;
                }
                continue;
            }
            let source: Snapshot = if is_snapshot {
                crate::sieve::read_log(path)?
            } else {
                relations::snapshot(path)?
            };
            if compact {
                pooled.push(source)?;
                continue;
            }
            bytes += serde_json::to_vec(&source)?.len() as u64;
            if bytes > crate::sieve::MAX_LOG_BYTES {
                return Err("aggregate relation source payload exceeds 256 MiB".into());
            }
            sources.push(source);
        }
        // Input order is retained as explicit provenance. Exact equations, rather
        // than hashes, determine duplicate collection progress.
        let data = if compact {
            Self::Shared(pooled.finish())
        } else if sources.len() == 1 {
            Self::Single(Box::new(sources.remove(0)))
        } else {
            Self::Multiple(Aggregate {
                schema: SCHEMA.into(),
                sources,
            })
        };
        data.verify()?;
        Ok((data, None))
    }
}
