//! Append-only, checksummed batches. ACK follows fsync; a worker has one batch in flight.
use super::*;
use num_bigint::BigUint;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};

const MAGIC: &[u8; 8] = b"ECLDPW01";
const HEADER: u64 = 40;
pub const MAX_RECORDS: usize = 8192;
const FIXED: usize = 68;
const FRAME_HEADER: u64 = 36;
const FRAME_OVERHEAD: u64 = FRAME_HEADER + 32;
pub const MAX_BATCH_BYTES: usize = FIXED + 48 * MAX_RECORDS;

pub(super) fn record_bytes(w: Walk) -> [u8; 48] {
    let mut out = [0; 48];
    for (i, word) in [w.x, w.y, w.a, w.b]
        .into_iter()
        .flat_map(|v| v.0)
        .enumerate()
    {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}
fn record(raw: &[u8]) -> Walk {
    let v = |offset: usize| {
        U(std::array::from_fn(|i| {
            u32::from_le_bytes(raw[offset + i * 4..offset + i * 4 + 4].try_into().unwrap())
        }))
    };
    Walk {
        x: v(0),
        y: v(12),
        a: v(24),
        b: v(36),
    }
}
pub(super) struct Batch {
    pub(super) job_id: [u8; 32],
    pub(super) worker: [u8; 16],
    pub(super) sequence: u64,
    pub(super) ops: u64,
    pub(super) records: Vec<Walk>,
}
impl Batch {
    pub fn decode(raw: &[u8]) -> Result<Self> {
        if !(FIXED..=MAX_BATCH_BYTES).contains(&raw.len()) {
            return Err("invalid batch length".into());
        }
        let count = u32::from_le_bytes(raw[64..68].try_into().unwrap()) as usize;
        if count > MAX_RECORDS || raw.len() != FIXED + count * 48 {
            return Err("invalid batch record count".into());
        }
        let worker = raw[32..48].try_into().unwrap();
        let sequence = u64::from_le_bytes(raw[48..56].try_into().unwrap());
        if worker == [0; 16] || sequence == 0 {
            return Err("worker identity and sequence must be nonzero".into());
        }
        Ok(Self {
            job_id: raw[..32].try_into().unwrap(),
            worker,
            sequence,
            ops: u64::from_le_bytes(raw[56..64].try_into().unwrap()),
            records: raw[FIXED..]
                .as_chunks::<48>()
                .0
                .iter()
                .map(|raw| record(raw))
                .collect(),
        })
    }
    pub(super) fn encode(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(FIXED + self.records.len() * 48);
        raw.extend(self.job_id);
        raw.extend(self.worker);
        raw.extend(self.sequence.to_le_bytes());
        raw.extend(self.ops.to_le_bytes());
        raw.extend((self.records.len() as u32).to_le_bytes());
        for w in &self.records {
            raw.extend(record_bytes(*w));
        }
        raw
    }
}
struct Worker {
    sequence: u64,
    digest: [u8; 32],
}
pub(super) struct Store {
    context: Context,
    file: File,
    _lock: runtime::JobLock,
    points: HashMap<(U, U), Walk>,
    workers: HashMap<[u8; 16], Worker>,
    ops: u64,
    bytes: u64,
    recovered: Option<BigUint>,
    poisoned: bool,
    validator: Validator,
}
impl Store {
    pub fn open(path: &Path, context: &Context) -> Result<Self> {
        let lock = runtime::JobLock::acquire(&runtime::sidecar(path, ".lock"))?;
        let mut file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let expected_header = [MAGIC.as_slice(), context.id.as_slice()].concat();
        if file.metadata()?.len() < HEADER {
            let mut partial = Vec::new();
            file.read_to_end(&mut partial)?;
            if !expected_header.starts_with(&partial) {
                return Err("invalid partial journal header".into());
            }
            // No batch could have been acknowledged before the initial header
            // completed. Recover an interrupted first creation, including length 0.
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&expected_header)?;
            file.sync_all()?;
            runtime::sync_parent(path)?;
        }
        if file.metadata()?.len() > context.manifest.max_journal_bytes {
            return Err("journal exceeds configured disk budget".into());
        }
        file.seek(SeekFrom::Start(0))?;
        let mut header = [0; HEADER as usize];
        file.read_exact(&mut header)?;
        if &header[..8] != MAGIC || header[8..] != context.id {
            return Err("journal belongs to a different cluster job".into());
        }
        let mut store = Self {
            context: context.clone(),
            file,
            _lock: lock,
            points: HashMap::new(),
            workers: HashMap::new(),
            ops: 0,
            bytes: HEADER,
            recovered: None,
            poisoned: false,
            validator: Validator::new(&context.reference),
        };
        let length = store.file.metadata()?.len();
        while store.bytes < length {
            // Only a short final frame can be a torn, unacknowledged append.
            // Complete frames with bad checksums fail closed, even at EOF.
            if length - store.bytes < FRAME_HEADER {
                store.truncate_tail()?;
                break;
            }
            let mut frame_header = [0; FRAME_HEADER as usize];
            store.file.read_exact(&mut frame_header)?;
            let size = u32::from_le_bytes(frame_header[..4].try_into().unwrap()) as usize;
            if frame_header != store.frame_header(size) {
                return Err("cluster journal frame header checksum mismatch".into());
            }
            if !(FIXED..=MAX_BATCH_BYTES).contains(&size) {
                return Err("invalid journal frame length".into());
            }
            if length - store.bytes < size as u64 + FRAME_OVERHEAD {
                store.truncate_tail()?;
                break;
            }
            let mut raw = vec![0; size];
            store.file.read_exact(&mut raw)?;
            let mut digest = [0; 32];
            store.file.read_exact(&mut digest)?;
            if digest != store.digest(&raw) {
                return Err("cluster journal checksum mismatch".into());
            }
            let batch = Batch::decode(&raw)?;
            if store.validate(&batch, digest)? {
                return Err("duplicate frame in journal".into());
            }
            store.apply(batch, digest);
            store.bytes += size as u64 + FRAME_OVERHEAD;
        }
        store.file.seek(SeekFrom::End(0))?;
        Ok(store)
    }
    fn truncate_tail(&mut self) -> Result<()> {
        self.file.set_len(self.bytes)?;
        self.file.sync_all()?;
        Ok(())
    }
    fn digest(&self, raw: &[u8]) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(self.context.id);
        hash.update(raw);
        hash.finalize().into()
    }
    fn frame_header(&self, size: usize) -> [u8; FRAME_HEADER as usize] {
        let mut header = [0; FRAME_HEADER as usize];
        let bytes = (size as u32).to_le_bytes();
        header[..4].copy_from_slice(&bytes);
        let mut hash = Sha256::new();
        hash.update(b"ecdlp-frame-length/v1");
        hash.update(self.context.id);
        hash.update(bytes);
        header[4..].copy_from_slice(&hash.finalize());
        header
    }
    /// Returns true only for a byte-identical replay of the last durable batch.
    fn validate(&self, batch: &Batch, digest: [u8; 32]) -> Result<bool> {
        if batch.job_id != self.context.id {
            return Err("batch belongs to a different cluster job".into());
        }
        let previous = self.workers.get(&batch.worker);
        if let Some(previous) = previous {
            if batch.sequence == previous.sequence && digest == previous.digest {
                return Ok(true);
            }
        }
        let expected = match previous {
            Some(worker) => worker
                .sequence
                .checked_add(1)
                .ok_or("worker sequence exhausted")?,
            None => 1,
        };
        if batch.sequence != expected {
            return Err("out-of-order or conflicting worker batch".into());
        }
        if previous.is_none() && self.workers.len() >= 1024 {
            return Err("worker limit reached".into());
        }
        self.ops
            .checked_add(batch.ops)
            .ok_or("cluster operation count overflow")?;
        let mut added = HashSet::new();
        let mask = (1u32 << self.context.manifest.job.dp_bits) - 1;
        let reference = &self.context.reference;
        for w in &batch.records {
            if !self.validator.valid(*w) || w.x.0[0] & mask != 0 {
                return Err("invalid cluster distinguished point".into());
            }
            let opposite_y = reference.negative_y(w.y);
            if !self.points.contains_key(&(w.x, w.y))
                && !self.points.contains_key(&(w.x, opposite_y))
            {
                added.insert((w.x, w.y.min(opposite_y)));
            }
        }
        if self.points.len() as u64 + added.len() as u64 > self.context.manifest.max_points {
            return Err("cluster distinguished-point storage budget reached".into());
        }
        Ok(false)
    }
    fn apply(&mut self, batch: Batch, digest: [u8; 32]) {
        let r = &self.context.reference;
        for w in batch.records {
            if let Some(old) = self.points.get(&(w.x, w.y)) {
                if self.recovered.is_none() {
                    self.recovered = r.recover(&self.context.target, *old, w);
                }
            } else if let Some(old) = self.points.get(&(w.x, r.negative_y(w.y))) {
                if self.recovered.is_none() {
                    self.recovered = r.recover_opposite(&self.context.target, *old, w);
                }
            } else {
                self.points.insert((w.x, w.y), w);
            }
        }
        self.ops += batch.ops;
        self.workers.insert(
            batch.worker,
            Worker {
                sequence: batch.sequence,
                digest,
            },
        );
    }
    pub fn ingest(&mut self, raw: &[u8]) -> Result<serde_json::Value> {
        if self.poisoned {
            return Err("journal write previously failed; close and replay before retrying".into());
        }
        let batch = Batch::decode(raw)?;
        let digest = self.digest(raw);
        let duplicate = self.validate(&batch, digest)?;
        let sequence = batch.sequence;
        let worker = batch.worker;
        if !duplicate {
            let size = raw.len() as u64 + FRAME_OVERHEAD;
            if self
                .bytes
                .checked_add(size)
                .is_none_or(|n| n > self.context.manifest.max_journal_bytes)
            {
                return Err("cluster journal disk budget reached".into());
            }
            // Poison before the first I/O: a partial/failed append must be
            // replayed and repaired before any further batches can be accepted.
            self.poisoned = true;
            self.file.write_all(&self.frame_header(raw.len()))?;
            self.file.write_all(raw)?;
            self.file.write_all(&digest)?;
            self.file.sync_all()?;
            self.bytes += size;
            self.apply(batch, digest);
            self.poisoned = false;
        }
        Ok(
            serde_json::json!({"job_id":hex::encode(self.context.id),"worker":hex::encode(worker),
            "sequence":sequence,"batch_sha256":hex::encode(digest),"durable":true,"replayed":duplicate}),
        )
    }
    pub fn status(&self) -> serde_json::Value {
        serde_json::json!({"job_id":hex::encode(self.context.id),"engine":ENGINE,
            "curve":self.context.manifest.job.curve,"distinguished_points":self.points.len(),
            "workers":self.workers.len(),"reported_operations":self.ops,"journal_bytes":self.bytes,
            "solution_verified":self.recovered.is_some(),"network_workers_available":true})
    }
    pub fn last_sequence(&self, worker: &[u8; 16]) -> u64 {
        self.workers.get(worker).map_or(0, |worker| worker.sequence)
    }
    pub fn solved(&self) -> bool {
        self.recovered.is_some()
    }
    pub fn save_proof(&self, directory: &Path) -> Result<()> {
        let Some(scalar) = &self.recovered else {
            return Ok(());
        };
        let path = directory.join("proof.json");
        let _lock = runtime::JobLock::acquire(&runtime::proof_lock_path(&path))?;
        let job = &self.context.manifest.job;
        if path.exists() {
            let proof = crate::read_proof(&path)?;
            crate::verify(&proof)?;
            if proof.curve_id != job.curve
                || proof.handle != job.handle
                || proof.beacon.round != job.beacon.round
            {
                return Err("existing cluster proof identity mismatch".into());
            }
            return Ok(());
        }
        let curve = CurveId::from_str(&job.curve).unwrap();
        let signature = ecdlp_core::verify::sign_with_scalar(
            curve,
            job.beacon.round,
            &job.handle,
            &hex::encode(self.context.reference.c.encode_coord(scalar)),
        )?;
        let elapsed = (chrono::Utc::now()
            - chrono::DateTime::parse_from_rfc3339(&job.created_utc)?.with_timezone(&chrono::Utc))
        .num_milliseconds();
        if elapsed < 0 {
            return Err(
                "clock is earlier than cluster job creation; cannot report elapsed time".into(),
            );
        }
        let proof = crate::Proof {
            schema: crate::SCHEMA.into(),
            curve_id: job.curve.clone(),
            handle: job.handle.clone(),
            beacon: job.beacon.clone(),
            public_key_compressed: job.public_key.clone(),
            message: ecdlp_core::curves::canonical_message(curve, job.beacon.round, &job.handle),
            signature_hex: signature,
            // Conservative end-to-end wall time, including coordinator downtime.
            compute_ms: (elapsed as u64).max(1),
            total_ops: self.ops,
            threads: self.workers.len(),
            engine_revision: format!("cluster-{ENGINE}"),
        };
        crate::verify(&proof)?;
        crate::save_new(&path, &proof)?;
        println!("Saved verified cluster proof: {}", path.display());
        Ok(())
    }
}

#[cfg(test)]
mod tests;
