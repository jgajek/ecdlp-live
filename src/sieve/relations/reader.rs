//! A bounded exact base pool for mathematical replay across many inputs.
use super::*;
use crate::sieve::linear::Control;
use std::collections::BTreeMap;

#[derive(Default)]
pub(in crate::sieve) struct Reader {
    bases: Vec<(Vec<u8>, VerifiedBase)>,
    hashes: BTreeMap<[u8; 32], Vec<usize>>,
    bytes: u64,
}
impl Reader {
    fn context(&mut self, manifest: &mut Manifest) -> Result<Context> {
        manifest.require_two_sided()?;
        let bytes = serde_json::to_vec(manifest.base())?;
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        let existing = self
            .hashes
            .get(&hash)
            .and_then(|ids| ids.iter().find(|&&i| self.bases[i].0 == bytes).copied());
        let index = if let Some(i) = existing {
            i
        } else {
            if self.bases.len() == 4096 || self.bytes + bytes.len() as u64 > super::super::MAX_BYTES
            {
                return Err("streamed factor-base pool exceeds its source/byte budget".into());
            }
            let proof = VerifiedBase::new(manifest.base().clone())?;
            self.bytes += bytes.len() as u64;
            let i = self.bases.len();
            self.bases.push((bytes, proof));
            self.hashes.entry(hash).or_default().push(i);
            i
        };
        manifest.rebind(self.bases[index].1 .0.clone());
        self.bases[index].1.context(manifest)
    }
    pub fn snapshot(
        &mut self,
        mut source: Snapshot,
        control: &Control,
        visitor: &mut impl FnMut(&Manifest, &Row) -> Result<()>,
    ) -> Result<()> {
        control.check()?;
        source.bounds()?;
        let ctx = self.context(&mut source.manifest)?;
        let mut previous = None;
        for row in &source.rows {
            control.check()?;
            if previous.is_some_and(|n| n >= row.index) {
                return Err("duplicate or unordered snapshot rows".into());
            }
            ctx.verify(&source.manifest, row)?;
            visitor(&source.manifest, row)?;
            previous = Some(row.index);
        }
        Ok(())
    }
    pub fn journal(
        &mut self,
        directory: &Path,
        expected: Option<(&Manifest, bool)>,
        control: &Control,
        visitor: &mut impl FnMut(&Manifest, &Row) -> Result<()>,
    ) -> Result<()> {
        control.check()?;
        let _lock = runtime::JobLock::acquire(&directory.join("collection.lock"))?;
        let mut manifest = match expected {
            Some((_, shared)) => storage::load_mode(directory, shared)?,
            None => load(directory)?,
        };
        if let Some((job, _)) = expected {
            if job.digest()? != manifest.digest()? {
                return Err("streamed batch child manifest does not match its saved plan".into());
            }
        }
        let ctx = self.context(&mut manifest)?;
        let _journal = journal::Log::visit_checked(
            &directory.join("relations.bin"),
            &manifest,
            &ctx,
            false,
            &|| control.check(),
            &mut |row| visitor(&manifest, row),
        )?;
        Ok(())
    }
}
