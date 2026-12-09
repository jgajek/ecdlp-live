//! Disjoint Frobenius shift families, replayed with immutable certified data.
use super::*;
use crate::runtime;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

const PROGRESS_SCHEMA: &str = "ecdlp-participant/field-shift-progress/v1";
const PROGRESS_BYTES: u64 = 16384;
const SAVE_EVERY: u64 = 256;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressRecord {
    schema: String,
    key: String,
    workers: usize,
    completed: Vec<u64>,
    checksum: String,
}
impl ProgressRecord {
    fn new(key: String, workers: usize, completed: Vec<u64>) -> Result<Self> {
        let mut record = Self {
            schema: PROGRESS_SCHEMA.into(),
            key,
            workers,
            completed,
            checksum: String::new(),
        };
        record.checksum = record.digest()?;
        record.verify()?;
        Ok(record)
    }
    fn digest(&self) -> Result<String> {
        digest(&(&self.schema, &self.key, self.workers, &self.completed))
    }
    fn verify(&self) -> Result<()> {
        if self.schema != PROGRESS_SCHEMA
            || self.key.len() != 64
            || !self.key.bytes().all(|b| b.is_ascii_hexdigit())
            || !(1..=256).contains(&self.workers)
            || self.completed.len() != self.workers
            || self.checksum != self.digest()?
        {
            return Err("invalid field-shift progress record".into());
        }
        Ok(())
    }
}
struct ProgressStore {
    path: PathBuf,
    key: String,
    workers: usize,
    writer: Mutex<()>,
}
impl ProgressStore {
    fn open(
        path: &Path,
        key: String,
        requested: usize,
        available: usize,
    ) -> Result<(Self, Vec<u64>)> {
        let previous = match fs::symlink_metadata(path) {
            Ok(meta) => {
                if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > PROGRESS_BYTES {
                    return Err("nonregular or oversized field-shift progress record".into());
                }
                let record: ProgressRecord = crate::sieve::read(path)?;
                record.verify()?;
                Some(record)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let record = match previous {
            Some(record) if record.key == key && record.completed.iter().any(|&n| n != 0) => {
                if record.workers > available {
                    return Err(
                        "field-shift resume requires at least the saved worker count".into(),
                    );
                }
                record
            }
            _ => {
                let record = ProgressRecord::new(key.clone(), requested, vec![0; requested])?;
                runtime::atomic_json(path, &record)?;
                record
            }
        };
        let completed = record.completed;
        Ok((
            Self {
                path: path.into(),
                key,
                workers: record.workers,
                writer: Mutex::new(()),
            },
            completed,
        ))
    }
    fn save(&self, cursors: &[AtomicU64]) -> Result<()> {
        let _guard = self
            .writer
            .lock()
            .map_err(|_| "field-shift checkpoint lock poisoned")?;
        let completed = cursors
            .iter()
            .map(|cursor| cursor.load(Ordering::Acquire))
            .collect();
        let record = ProgressRecord::new(self.key.clone(), self.workers, completed)?;
        runtime::atomic_json(&self.path, &record)
    }
}

fn progress_key(
    view: &ReadOnly<'_>,
    projected: &Fp2,
    shift: &BigUint,
    binding: &str,
) -> Result<String> {
    let logs = digest(
        &view
            .logs
            .iter()
            .map(|(column, value)| (column, value.to_str_radix(16)))
            .collect::<Vec<_>>(),
    )?;
    digest(&(
        binding,
        view.group.p.to_str_radix(16),
        view.group.n.to_str_radix(16),
        [
            view.alpha.re.to_str_radix(16),
            view.alpha.im.to_str_radix(16),
        ],
        [
            view.generator.re.to_str_radix(16),
            view.generator.im.to_str_radix(16),
        ],
        [projected.re.to_str_radix(16), projected.im.to_str_radix(16)],
        shift.to_str_radix(16),
        [
            view.kappa[0].to_str_radix(16),
            view.kappa[1].to_str_radix(16),
        ],
        logs,
    ))
}
fn family_offset(worker: usize, completed: u64, workers: usize) -> BigUint {
    BigUint::from(worker) + BigUint::from(completed) * BigUint::from(workers)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search(
    runtime: &Runtime,
    setup: &Prepared,
    input: &Fp2,
    trials: u64,
    seed: u64,
    control: &linear::Control,
    purpose: cache::Purpose,
    h: &BigUint,
    h_inverse: &BigUint,
    inverse_im: &BigUint,
) -> Result<(BigUint, u64)> {
    control.check()?;
    let p = &runtime.group.p;
    let n = &runtime.group.n;
    let mut rng = SplitMix64::new(seed);
    let bytes: Vec<_> = (0..2).flat_map(|_| rng.next_u64().to_le_bytes()).collect();
    let shift = BigUint::from_bytes_le(&bytes) % n;
    let target = input.multiply(&runtime.generator.pow(&shift, p), p);
    let projected_input = input.pow(h, p);
    // Keep the first legacy attempt, including the one-trial behavior, before
    // allocating the remaining budget to independent degree-three candidates.
    if let Some(value) = setup.linear(runtime, &target, inverse_im, control)? {
        let result = (value + n - &shift) % n;
        if runtime.generator.pow(&(h * &result), p) != projected_input {
            return Err("linear lift failed exact field verification".into());
        }
        runtime.remember(input, &result, purpose, control)?;
        return Ok((result, 1));
    }
    if trials == 1 {
        return Err("field-target trials exhausted without a verified result; wider splitting or descent is required".into());
    }
    let view = ReadOnly::from(runtime);
    let (result, count) = search_workers(
        &view,
        setup,
        &projected_input,
        &shift,
        trials,
        1,
        control,
        h,
        h_inverse,
        None,
    )?;
    runtime.remember(input, &result, purpose, control)?;
    Ok((result, count))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search_workers(
    view: &ReadOnly<'_>,
    setup: &Prepared,
    projected_input: &Fp2,
    shift: &BigUint,
    trials: u64,
    consumed: u64,
    control: &linear::Control,
    h: &BigUint,
    h_inverse: &BigUint,
    progress: Option<(&Path, &str)>,
) -> Result<(BigUint, u64)> {
    if consumed >= trials {
        return Err("field-target trial budget exhausted before parallel search".into());
    }
    let p = &view.group.p;
    let n = &view.group.n;
    let step = view.generator.pow(h, p);
    let projected = projected_input.multiply(&step.pow(shift, p), p);
    let available = control.thread_limit();
    let requested = available.min((trials - consumed) as usize);
    let (checkpoint, initial) = match progress {
        Some((path, binding)) => {
            let (store, completed) = ProgressStore::open(
                path,
                progress_key(view, projected_input, shift, binding)?,
                requested,
                available,
            )?;
            (Some(store), completed)
        }
        None => (None, vec![0; requested]),
    };
    let workers = initial.len();
    let stride_shift = BigUint::from(workers);
    let stride = step.pow(&stride_shift, p);
    let counter = AtomicU64::new(consumed);
    let cursors: Vec<_> = initial.into_iter().map(AtomicU64::new).collect();
    let found = AtomicBool::new(false);
    let winner = Mutex::new(None::<BigUint>);
    let outcome = control.run_workers(workers, |worker| {
        let attempt = || -> Result<()> {
            let mut completed = cursors[worker].load(Ordering::Acquire);
            let offset = family_offset(worker, completed, workers);
            let mut family_shift = (shift + &offset) % n;
            let mut family_target = projected.multiply(&step.pow(&offset, p), p);
            'families: loop {
                control.check()?;
                if found.load(Ordering::Acquire) || counter.load(Ordering::Acquire) >= trials {
                    break;
                }
                let basis = lattice::basis(view.alpha, &family_target, p, control)?;
                for (exact_norm, lift) in candidates(basis, p) {
                    if found.load(Ordering::Acquire) {
                        break 'families;
                    }
                    loop {
                        let count = counter.load(Ordering::Relaxed);
                        if count >= trials {
                            break 'families;
                        }
                        if counter
                            .compare_exchange_weak(
                                count,
                                count + 1,
                                Ordering::AcqRel,
                                Ordering::Relaxed,
                            )
                            .is_ok()
                        {
                            break;
                        }
                    }
                    control.check()?;
                    let value = image(&lift, view.alpha, p);
                    if value.re.is_zero() && value.im.is_zero() {
                        continue;
                    }
                    if value != family_target.multiply(&conjugate(&value, p), p) {
                        return Err("quartic lift failed its complete Frobenius congruence".into());
                    }
                    if let Some(log) = setup.leaf_view(view, &lift, &exact_norm, control)? {
                        let result = (log * 2u32 * h_inverse + n - &family_shift) % n;
                        if &view.generator.pow(&(h * &result), p) != projected_input {
                            return Err("Frobenius lift failed exact field verification".into());
                        }
                        let mut slot = winner
                            .lock()
                            .map_err(|_| "quartic split winner lock poisoned")?;
                        if slot.is_none() {
                            *slot = Some(result);
                            found.store(true, Ordering::Release);
                        }
                        break 'families;
                    }
                }
                completed = completed
                    .checked_add(1)
                    .ok_or("field-shift cursor exhausted")?;
                cursors[worker].store(completed, Ordering::Release);
                if completed % SAVE_EVERY == 0 {
                    if let Some(store) = &checkpoint {
                        store.save(&cursors)?;
                    }
                }
                family_shift = (family_shift + &stride_shift) % n;
                family_target = family_target.multiply(&stride, p);
            }
            Ok(())
        };
        attempt().map_err(|error| error.to_string())
    });
    if let Some(store) = &checkpoint {
        store.save(&cursors)?;
    }
    outcome?;
    let count = counter.load(Ordering::Acquire);
    let result = winner
        .lock()
        .map_err(|_| "quartic split winner lock poisoned")?
        .take();
    if let Some(result) = result {
        return Ok((result, count));
    }
    Err("field-target trials exhausted without a verified result; wider splitting or descent is required".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ecdlp-shift-progress-{}-{nonce}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let path = fs::canonicalize(&self.0).unwrap();
            let root = fs::canonicalize(std::env::temp_dir()).unwrap();
            assert_eq!(path.parent(), Some(root.as_path()));
            assert!(path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ecdlp-shift-progress-"));
            fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn completed_family_cursors_resume_without_gaps_and_reject_changed_identity() {
        let temp = Temp::new();
        let path = temp.0.join("progress.json");
        let key = "a".repeat(64);
        let (store, initial) = ProgressStore::open(&path, key.clone(), 4, 4).unwrap();
        assert_eq!(initial, vec![0; 4]);
        let cursors: Vec<_> = [3, 1, 0, 4].into_iter().map(AtomicU64::new).collect();
        store.save(&cursors).unwrap();
        let (_, resumed) = ProgressStore::open(&path, key.clone(), 4, 4).unwrap();
        assert_eq!(resumed, vec![3, 1, 0, 4]);
        let (wider_pool, unchanged) = ProgressStore::open(&path, key.clone(), 8, 8).unwrap();
        assert_eq!(wider_pool.workers, 4);
        assert_eq!(unchanged, resumed);
        assert!(ProgressStore::open(&path, key.clone(), 2, 2).is_err());
        let searched: std::collections::BTreeSet<_> = resumed
            .iter()
            .enumerate()
            .flat_map(|(worker, &count)| (0..count).map(move |k| family_offset(worker, k, 4)))
            .collect();
        let continued: std::collections::BTreeSet<_> = resumed
            .iter()
            .enumerate()
            .flat_map(|(worker, &count)| {
                (count..count + 3).map(move |k| family_offset(worker, k, 4))
            })
            .collect();
        assert!(searched.is_disjoint(&continued));
        assert_eq!(searched.len() + continued.len(), 20);
        assert_eq!(searched.union(&continued).next().unwrap(), &BigUint::zero());

        let mut record: ProgressRecord = crate::sieve::read(&path).unwrap();
        record.completed[0] += 1;
        runtime::atomic_json(&path, &record).unwrap();
        assert!(ProgressStore::open(&path, key.clone(), 4, 4).is_err());
        record.completed[0] -= 1;
        runtime::atomic_json(&path, &record).unwrap();
        let (_, reset) = ProgressStore::open(&path, "b".repeat(64), 2, 4).unwrap();
        assert_eq!(reset, vec![0; 2]);
    }

    #[test]
    fn independent_shift_workers_accept_only_a_verified_field_answer_within_the_trial_cap() {
        let runtime = super::super::super::tests::runtime();
        let mut control = linear::Control::new(
            Instant::now() + Duration::from_secs(120),
            Arc::new(AtomicBool::new(false)),
        );
        control.set_threads(4).unwrap();
        let prepared = Prepared::new(&runtime, &control).unwrap();
        let h = (&runtime.group.p * &runtime.group.p - 1u32) / &runtime.group.n;
        let inverse = (&h % &runtime.group.n).modinv(&runtime.group.n).unwrap();
        let input = Fp2::one();
        let (log, count) = search_workers(
            &ReadOnly::from(&runtime),
            &prepared,
            &input,
            &BigUint::zero(),
            1_000_000,
            1,
            &control,
            &h,
            &inverse,
            None,
        )
        .unwrap();
        assert!((2..=1_000_000).contains(&count));
        assert_eq!(log, BigUint::zero());
        assert_eq!(runtime.generator.pow(&(&h * &log), &runtime.group.p), input);
        let certified_logs = runtime.logs.clone();
        let closed = Prepared::with_logs(&runtime, &certified_logs, &control).unwrap();
        let view = ReadOnly {
            logs: &certified_logs,
            ..ReadOnly::from(&runtime)
        };
        let (resumed, count) = search_workers(
            &view,
            &closed,
            &input,
            &BigUint::zero(),
            1_000_000,
            999_900,
            &control,
            &h,
            &inverse,
            None,
        )
        .unwrap();
        assert_eq!(resumed, BigUint::zero());
        assert!((999_901..=1_000_000).contains(&count));
    }
}
