//! Bounded, independently checked answers. Caller holds the forest's OS lock.
use super::*;
use crate::runtime;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
};

const MAX_FIELDS: usize = 64;
const MAX_BYTES: u64 = 65536;
const KEY: &str = "ecdlp-participant/field-result-key/v1";
const GENERATOR: &str = "generator.json";
const PENDING: &str = ".pending";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::sieve::logarithms::values) enum Purpose {
    Field,
    CurveGenerator,
}

pub(in crate::sieve::logarithms::values) struct Cache {
    directory: PathBuf,
    polynomial: polynomial::Certificate,
    polynomial_bytes: Vec<u8>,
    polynomial_sha256: String,
    order: BigUint,
}
impl Cache {
    pub fn new(directory: PathBuf, polynomial: polynomial::Certificate) -> Result<Self> {
        let order = Supersingular::new(
            CurveId::from_str(polynomial.curve()).ok_or("unknown cached field curve")?,
        )?
        .n;
        let result = Self {
            polynomial_bytes: serde_json::to_vec(&polynomial)?,
            polynomial_sha256: polynomial.digest()?,
            polynomial,
            directory,
            order,
        };
        result.inventory()?;
        Ok(result)
    }
    fn inventory(&self) -> Result<Vec<(std::time::SystemTime, PathBuf)>> {
        let meta = match fs::symlink_metadata(&self.directory) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err("field-result cache must be a regular directory".into());
        }
        let mut fields = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() || entry.metadata()?.len() > MAX_BYTES {
                return Err("nonregular or oversized field-result cache entry".into());
            }
            let name = entry.file_name();
            let name = name.to_str().ok_or("invalid field-result cache filename")?;
            if matches!(name, GENERATOR | PENDING) {
                continue;
            }
            if !name.strip_suffix(".json").is_some_and(|id| {
                id.len() == 64
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            }) {
                return Err("unrecognized field-result cache entry".into());
            }
            fields.push((entry.metadata()?.modified()?, entry.path()));
            if fields.len() > MAX_FIELDS {
                return Err("field-result cache exceeds 64 ordinary entries".into());
            }
        }
        fields.sort();
        Ok(fields)
    }
    fn coordinates(input: &Fp2) -> [String; 2] {
        [input.re.to_str_radix(16), input.im.to_str_radix(16)]
    }
    fn path(&self, coordinates: &[String; 2], purpose: Purpose) -> Result<PathBuf> {
        let name = if purpose == Purpose::CurveGenerator {
            GENERATOR.into()
        } else {
            format!(
                "{}.json",
                digest(&(KEY, &self.polynomial_sha256, coordinates))?
            )
        };
        Ok(self.directory.join(name))
    }
    fn read(&self, path: &Path, control: &linear::Control) -> Result<Option<Proof>> {
        control.check()?;
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > MAX_BYTES {
            return Err("nonregular or oversized cached field proof".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("cached field proof exceeds 64 KiB".into());
        }
        let proof: Proof = serde_json::from_slice(&bytes)?;
        // The digest locates candidates; compare the complete polynomial too.
        if serde_json::to_vec(&proof.polynomial)? != self.polynomial_bytes {
            return Err("cached field proof belongs to a different polynomial".into());
        }
        verify(&proof)?;
        control.check()?;
        Ok(Some(proof))
    }
    fn exact(
        &self,
        path: &Path,
        coordinates: &[String; 2],
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        let Some(proof) = self.read(path, control)? else {
            return Ok(None);
        };
        if proof.element != *coordinates {
            return Err("cached field proof does not match its requested input".into());
        }
        Ok(Some(crate::sieve::number(&proof.logarithm, &self.order)?))
    }
    pub fn load(
        &self,
        input: &Fp2,
        purpose: Purpose,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        control.check()?;
        self.inventory()?;
        let coordinates = Self::coordinates(input);
        if let Some(value) =
            self.exact(&self.path(&coordinates, purpose)?, &coordinates, control)?
        {
            return Ok(Some(value));
        }
        if purpose == Purpose::CurveGenerator {
            return self.exact(
                &self.path(&coordinates, Purpose::Field)?,
                &coordinates,
                control,
            );
        }
        if let Some(proof) = self.read(&self.directory.join(GENERATOR), control)? {
            if proof.element == coordinates {
                return Ok(Some(crate::sieve::number(&proof.logarithm, &self.order)?));
            }
        }
        Ok(None)
    }
    /// Replace the oldest ordinary answer at capacity; never evict G's slot.
    pub fn store(
        &self,
        input: &Fp2,
        value: &BigUint,
        purpose: Purpose,
        control: &linear::Control,
    ) -> Result<()> {
        control.check()?;
        let coordinates = Self::coordinates(input);
        let proof = Proof {
            schema: SCHEMA.into(),
            polynomial: self.polynomial.clone(),
            element: coordinates.clone(),
            logarithm: value.to_str_radix(16),
        };
        verify(&proof)?;
        control.check()?;
        let fields = self.inventory()?;
        let path = self.path(&coordinates, purpose)?;
        if let Some(previous) = self.exact(&path, &coordinates, control)? {
            if previous != *value {
                return Err("cached field answer contradicts the recovered value".into());
            }
            return Ok(());
        }
        let mut bytes = serde_json::to_vec_pretty(&proof)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_BYTES {
            return Err("field-result proof exceeds 64 KiB".into());
        }
        fs::create_dir_all(&self.directory)?;
        // One fixed temporary name bounds interrupted publications as well.
        // A partial pending file is never loaded as an answer.
        let pending = self.directory.join(PENDING);
        let mut file = fs::File::create(&pending)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        control.check()?;
        if purpose == Purpose::Field && fields.len() == MAX_FIELDS {
            // All victims are validated regular files in this reserved directory.
            // Unlink before rename to keep even interrupted states within quota.
            fs::remove_file(&fields[0].1)?;
        }
        fs::rename(pending, &path)?;
        runtime::sync_parent(&path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
