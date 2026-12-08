//! Private temporary records. Trusted in-memory digests bind every later read;
//! a recomputed on-disk checksum cannot substitute different record contents.
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::{BufWriter, Read, Seek, SeekFrom, Write},
};
const MAX_RECORD: u32 = 8 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub previous: Option<u32>,
    pub key: equation::Key,
    pub source: u32,
    pub row: relations::Row,
}
pub(super) struct Meta {
    offset: u64,
    digest: [u8; 32],
    pub terms: u32,
}
pub(super) struct Spool {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
    reader: Option<File>,
    pub bytes: u64,
    limit: u64,
    poisoned: bool,
}
impl Spool {
    pub fn new(parent: &Path, limit: u64) -> Result<Self> {
        let mut random = [0u8; 16];
        getrandom::getrandom(&mut random)?;
        let path = parent.join(format!("ecdlp-filter-{}.tmp", hex::encode(random)));
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        let mut spool = Self {
            path,
            writer: Some(BufWriter::with_capacity(65536, file)),
            reader: None,
            bytes: 0,
            limit,
            poisoned: false,
        };
        spool.reader = Some(File::open(&spool.path)?);
        Ok(spool)
    }
    pub fn append(&mut self, record: &Record) -> Result<Meta> {
        if self.poisoned {
            return Err("filter spool is poisoned after an I/O failure".into());
        }
        let payload = serde_json::to_vec(record)?;
        let size = u32::try_from(payload.len())?;
        if size == 0 || size > MAX_RECORD || self.bytes + u64::from(size) + 36 > self.limit {
            return Err("filter spool byte/record budget exceeded".into());
        }
        let digest: [u8; 32] = Sha256::digest(&payload).into();
        let meta = Meta {
            offset: self.bytes,
            digest,
            terms: (record.row.powers.iter().map(Vec::len).sum::<usize>() + 2).try_into()?,
        };
        self.poisoned = true;
        let writer = self.writer.as_mut().unwrap();
        writer.write_all(&size.to_le_bytes())?;
        writer.write_all(&payload)?;
        writer.write_all(&digest)?;
        self.bytes += u64::from(size) + 36;
        self.poisoned = false;
        Ok(meta)
    }
    pub fn read(&mut self, meta: &Meta) -> Result<Record> {
        if self.poisoned {
            return Err("filter spool is poisoned after an I/O failure".into());
        }
        self.writer.as_mut().unwrap().flush()?;
        let reader = self.reader.as_mut().unwrap();
        reader.seek(SeekFrom::Start(meta.offset))?;
        let mut size = [0; 4];
        reader.read_exact(&mut size)?;
        let n = u32::from_le_bytes(size);
        if n == 0 || n > MAX_RECORD || meta.offset + u64::from(n) + 36 > self.bytes {
            return Err("invalid filter spool record length".into());
        }
        let mut payload = vec![0; n as usize];
        reader.read_exact(&mut payload)?;
        let mut stored = [0; 32];
        reader.read_exact(&mut stored)?;
        let actual: [u8; 32] = Sha256::digest(&payload).into();
        if stored != meta.digest || actual != meta.digest {
            return Err("filter spool record changed after verification".into());
        }
        Ok(serde_json::from_slice(&payload)?)
    }
    pub fn sync(&mut self) -> Result<()> {
        if self.poisoned {
            return Err("filter spool is poisoned after an I/O failure".into());
        }
        let writer = self.writer.as_mut().unwrap();
        writer.flush()?;
        writer.get_ref().sync_all()?;
        Ok(())
    }
}
impl Drop for Spool {
    fn drop(&mut self) {
        // Close both handles before removing this uniquely created private file.
        self.writer.take();
        self.reader.take();
        let _ = fs::remove_file(&self.path);
    }
}
