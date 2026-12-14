//! Shared immutable factor bases with exact interning and bounded compact output.
use super::*;
use crate::sieve::{
    factor_base::FactorBase,
    relations::{Manifest, Row, VerifiedBase},
};
use std::{
    io::{self, BufWriter, Write},
    sync::Arc,
};
const SCHEMA: &str = "ecdlp-participant/sieve-relation-sources/v2";
pub(super) const MAX_SOURCES: usize = 4096;
#[derive(Clone)]
pub(in crate::sieve::logarithms) struct Bundle {
    schema: String,
    bases: Vec<Arc<FactorBase>>,
    sources: Vec<Snapshot>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    manifest: Manifest<usize>,
    rows: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema: String,
    factor_bases: Vec<Arc<FactorBase>>,
    sources: Vec<Item>,
}
#[derive(Serialize)]
struct ItemRef<'a> {
    manifest: Manifest<usize>,
    rows: &'a [Row],
}
#[derive(Serialize)]
struct WireRef<'a> {
    schema: &'a str,
    factor_bases: &'a [Arc<FactorBase>],
    sources: Vec<ItemRef<'a>>,
}
impl Serialize for Bundle {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        let sources = self
            .sources
            .iter()
            .map(|source| {
                let index = self.index(source).map_err(serde::ser::Error::custom)?;
                Ok(ItemRef {
                    manifest: source.manifest.reference(index),
                    rows: &source.rows,
                })
            })
            .collect::<std::result::Result<Vec<_>, S::Error>>()?;
        WireRef {
            schema: &self.schema,
            factor_bases: &self.bases,
            sources,
        }
        .serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for Bundle {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        if wire.sources.is_empty()
            || wire.sources.len() > MAX_SOURCES
            || wire.factor_bases.is_empty()
            || wire.factor_bases.len() > wire.sources.len()
        {
            return Err(serde::de::Error::custom(
                "invalid shared source or base count",
            ));
        }
        let sources = wire
            .sources
            .into_iter()
            .map(|source| {
                Ok(Snapshot {
                    manifest: source
                        .manifest
                        .resolve(&wire.factor_bases)
                        .map_err(serde::de::Error::custom)?,
                    rows: source.rows,
                })
            })
            .collect::<std::result::Result<Vec<_>, D::Error>>()?;
        Ok(Self {
            schema: wire.schema,
            bases: wire.factor_bases,
            sources,
        })
    }
}
impl Bundle {
    pub(super) fn sources(&self) -> &[Snapshot] {
        &self.sources
    }
    pub(super) fn into_sources(self) -> Vec<Snapshot> {
        self.sources
    }
    fn index(&self, source: &Snapshot) -> Result<usize> {
        self.bases
            .iter()
            .position(|base| Arc::ptr_eq(base, source.manifest.base()))
            .ok_or_else(|| "unpooled factor base in shared source".into())
    }
    pub(super) fn check_structure(&self) -> Result<()> {
        if self.schema != SCHEMA
            || self.sources.is_empty()
            || self.sources.len() > MAX_SOURCES
            || self.bases.is_empty()
            || self.bases.len() > self.sources.len()
        {
            return Err("invalid shared source schema or dimensions".into());
        }
        let mut seen = vec![false; self.bases.len()];
        let mut next = 0;
        for source in &self.sources {
            let index = self.index(source)?;
            if !seen[index] {
                if index != next {
                    return Err("factor-base pool is not in first-use order".into());
                }
                seen[index] = true;
                next += 1;
            }
        }
        if next != self.bases.len() {
            return Err("unused shared factor base".into());
        }
        let mut values: Vec<Vec<u8>> = Vec::new();
        let mut hashes: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for base in &self.bases {
            let bytes = serde_json::to_vec(base)?;
            let hash = hex::encode(Sha256::digest(&bytes));
            if hashes
                .get(&hash)
                .is_some_and(|indices| indices.iter().any(|&i| values[i] == bytes))
            {
                return Err("duplicate shared factor-base value".into());
            }
            hashes.entry(hash).or_default().push(values.len());
            values.push(bytes);
        }
        Ok(())
    }
    pub(super) fn verify(&self) -> Result<()> {
        self.check_structure()?;
        let verified = self
            .bases
            .iter()
            .cloned()
            .map(VerifiedBase::new)
            .collect::<Result<Vec<_>>>()?;
        for source in &self.sources {
            verified[self.index(source)?].verify(source)?;
        }
        Ok(())
    }
    pub(super) fn verify_controlled(&self, control: &crate::sieve::linear::Control) -> Result<()> {
        control.check()?;
        self.check_structure()?;
        let mut verified = Vec::with_capacity(self.bases.len());
        for base in &self.bases {
            control.check()?;
            verified.push(VerifiedBase::new(base.clone())?);
        }
        for source in &self.sources {
            verified[self.index(source)?].verify_controlled(source, control)?;
        }
        control.check()
    }
}
pub(super) struct Builder {
    bundle: Bundle,
    values: Vec<Vec<u8>>,
    hashes: BTreeMap<String, Vec<usize>>,
    bytes: u64,
    rows: usize,
    terms: usize,
}
impl Builder {
    pub(super) fn new() -> Self {
        Self {
            bundle: Bundle {
                schema: SCHEMA.into(),
                bases: Vec::new(),
                sources: Vec::new(),
            },
            values: Vec::new(),
            hashes: BTreeMap::new(),
            bytes: 0,
            rows: 0,
            terms: 0,
        }
    }
    pub(super) fn push(&mut self, mut source: Snapshot) -> Result<()> {
        self.rows += source.rows.len();
        self.terms += source
            .rows
            .iter()
            .map(|r| r.powers.iter().map(Vec::len).sum::<usize>() + 2)
            .sum::<usize>();
        if self.rows > crate::sieve::MAX_RELATION_ROWS
            || self.terms > crate::sieve::MAX_RELATION_TERMS
            || self.bundle.sources.len() == MAX_SOURCES
        {
            return Err("shared source row, term or source budget exceeded".into());
        }
        let bytes = serde_json::to_vec(source.manifest.base())?;
        let hash = hex::encode(Sha256::digest(&bytes));
        // Hashes only index candidates. Exact canonical bytes decide equality.
        let existing = self
            .hashes
            .get(&hash)
            .and_then(|indices| indices.iter().find(|&&i| self.values[i] == bytes).copied());
        let index = if let Some(index) = existing {
            index
        } else {
            self.bytes += bytes.len() as u64;
            let index = self.bundle.bases.len();
            self.hashes.entry(hash).or_default().push(index);
            self.values.push(bytes);
            self.bundle.bases.push(source.manifest.base().clone());
            index
        };
        self.bytes += serde_json::to_vec(&ItemRef {
            manifest: source.manifest.reference(index),
            rows: &source.rows,
        })?
        .len() as u64;
        if self.bytes > crate::sieve::MAX_LOG_BYTES {
            return Err("shared source payload exceeds 256 MiB".into());
        }
        source.manifest.rebind(self.bundle.bases[index].clone());
        self.bundle.sources.push(source);
        Ok(())
    }
    pub(super) fn finish(self) -> Bundle {
        self.bundle
    }
}
pub(super) fn check_size(value: &impl Serialize) -> Result<()> {
    struct Count(usize);
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 = self
                .0
                .checked_add(bytes.len())
                .ok_or_else(|| io::Error::other("shared source size overflow"))?;
            if self.0 as u64 >= crate::sieve::MAX_LOG_BYTES {
                return Err(io::Error::other(
                    "shared source exceeds 256 MiB including newline",
                ));
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(Count(0), value)?;
    Ok(())
}
pub(super) fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    check_size(value)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    {
        let mut writer = BufWriter::with_capacity(65536, &mut file);
        serde_json::to_writer(&mut writer, value)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
    }
    file.sync_all()?;
    crate::runtime::sync_parent(path)?;
    Ok(())
}
#[cfg(test)]
mod tests;
