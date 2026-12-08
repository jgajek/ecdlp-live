//! Bounded streaming frames. Incomplete final writes can be retried; complete
//! checksum or mathematical failures are never truncated away.
use super::{Context, Manifest, Row, FRAME_ROWS};
use crate::{runtime, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
const MAGIC: &[u8; 8] = b"ECDREL01";
const MAX_FRAME: u32 = 8 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    from: u64,
    to: u64,
    rows: Vec<Row>,
}
pub(super) struct State {
    pub cursor: u64,
    pub rows: u64,
    pub bytes: u64,
}
pub(super) struct Log {
    file: File,
    id: [u8; 32],
    pub state: State,
    poisoned: bool,
}
fn checksum(id: &[u8; 32], length: &[u8; 4], payload: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(id);
    h.update(length);
    h.update(payload);
    h.finalize().into()
}
impl Log {
    pub fn open(path: &Path, job: &Manifest, ctx: &Context, repair: bool) -> Result<Self> {
        Self::visit(path, job, ctx, repair, &mut |_| Ok(()))
    }
    pub fn visit(
        path: &Path,
        job: &Manifest,
        ctx: &Context,
        repair: bool,
        visitor: &mut impl FnMut(&Row) -> Result<()>,
    ) -> Result<Self> {
        Self::visit_checked(path, job, ctx, repair, &|| Ok(()), visitor)
    }
    pub fn visit_checked(
        path: &Path,
        job: &Manifest,
        ctx: &Context,
        repair: bool,
        check: &impl Fn() -> Result<()>,
        visitor: &mut impl FnMut(&Row) -> Result<()>,
    ) -> Result<Self> {
        check()?;
        let mut options = OpenOptions::new();
        options.read(true);
        if repair {
            options.write(true).create(true).truncate(false);
        }
        let mut file = options.open(path)?;
        file.try_lock()?;
        let id = job.digest()?;
        let header = [MAGIC.as_slice(), &id].concat();
        let length = file.metadata()?.len();
        if length < header.len() as u64 {
            let mut prefix = Vec::new();
            file.read_to_end(&mut prefix)?;
            if !repair || !header.starts_with(&prefix) {
                return Err("incomplete or invalid relation journal header".into());
            }
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&header)?;
            file.sync_all()?;
            runtime::sync_parent(path)?;
        } else {
            let mut actual = [0u8; 40];
            file.read_exact(&mut actual)?;
            if actual.as_slice() != header {
                return Err("relation journal belongs to another manifest".into());
            }
        }
        let length = file.metadata()?.len();
        let mut state = State {
            cursor: 0,
            rows: 0,
            bytes: 40,
        };
        while state.bytes < length {
            check()?;
            if length - state.bytes < 4 {
                break;
            }
            let mut size = [0; 4];
            file.read_exact(&mut size)?;
            let n = u32::from_le_bytes(size);
            if n == 0 || n > MAX_FRAME {
                return Err("invalid relation frame length".into());
            }
            if length - state.bytes < 4 + u64::from(n) + 32 {
                break;
            }
            let mut payload = vec![0; n as usize];
            file.read_exact(&mut payload)?;
            let mut digest = [0; 32];
            file.read_exact(&mut digest)?;
            if checksum(&id, &size, &payload) != digest {
                return Err("relation frame checksum mismatch".into());
            }
            let frame: Frame = serde_json::from_slice(&payload)?;
            if frame.from != state.cursor
                || frame.to <= frame.from
                || frame.to > job.total()
                || frame.rows.len() > FRAME_ROWS
            {
                return Err("invalid relation frame cursor or row count".into());
            }
            let mut previous = None;
            for row in &frame.rows {
                check()?;
                if row.index < frame.from
                    || row.index >= frame.to
                    || previous.is_some_and(|p| p >= row.index)
                {
                    return Err("relation frame contains repeated or misplaced rows".into());
                }
                ctx.verify(job, row)?;
                visitor(row)?;
                previous = Some(row.index);
            }
            state.cursor = frame.to;
            state.rows += frame.rows.len() as u64;
            state.bytes += 4 + u64::from(n) + 32;
        }
        if state.bytes != length {
            if !repair {
                return Err("incomplete final relation frame; resume collection to recover".into());
            }
            file.set_len(state.bytes)?;
            file.sync_all()?;
        }
        file.seek(SeekFrom::Start(state.bytes))?;
        Ok(Self {
            file,
            id,
            state,
            poisoned: false,
        })
    }
    pub fn append(&mut self, to: u64, rows: &[Row], max_bytes: u64) -> Result<()> {
        if self.poisoned {
            return Err("relation writer is poisoned after an I/O failure".into());
        }
        if to == self.state.cursor && rows.is_empty() {
            return Ok(());
        }
        if to <= self.state.cursor || rows.len() > FRAME_ROWS {
            return Err("invalid relation append cursor/count".into());
        }
        let frame = Frame {
            from: self.state.cursor,
            to,
            rows: rows.to_vec(),
        };
        let payload = serde_json::to_vec(&frame)?;
        if payload.len() > MAX_FRAME as usize {
            return Err("relation frame exceeds limit".into());
        }
        let size = (payload.len() as u32).to_le_bytes();
        let digest = checksum(&self.id, &size, &payload);
        let bytes = self.state.bytes + payload.len() as u64 + 36;
        if bytes > max_bytes {
            return Err(
                "relation journal disk budget exhausted; raise --max-bytes to resume".into(),
            );
        }
        self.poisoned = true;
        self.file.write_all(&size)?;
        self.file.write_all(&payload)?;
        self.file.write_all(&digest)?;
        self.file.sync_all()?;
        self.state = State {
            cursor: to,
            rows: self.state.rows + rows.len() as u64,
            bytes,
        };
        self.poisoned = false;
        Ok(())
    }
}
