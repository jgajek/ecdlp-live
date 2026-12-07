//! Durable state and operating-system locks shared by orchestration commands.
use crate::Result;
use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

pub struct JobLock {
    _file: File,
}
impl JobLock {
    pub fn acquire(path: &Path) -> Result<Self> {
        Self::try_acquire(path)?.ok_or_else(|| {
            format!(
                "another process owns {}; wait for that job to finish",
                path.display()
            )
            .into()
        })
    }
    pub fn try_acquire(path: &Path) -> Result<Option<Self>> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}
pub fn proof_lock_path(proof: &Path) -> PathBuf {
    sidecar(proof, ".solver.lock")
}
/// Append to the full filename: `a.bin` and `a.json` must never share a sidecar.
pub fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}
/// Persist new/renamed directory entries where directory fsync is supported.
pub fn sync_parent(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        File::open(parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
pub fn lock_checkpoint(path: Option<&Path>) -> Result<Option<JobLock>> {
    path.map(|path| JobLock::acquire(&sidecar(path, ".lock")))
        .transpose()
}
pub fn atomic_json(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let tmp = sidecar(path, ".json.tmp");
    let mut file = File::create(&tmp)?;
    {
        // serde emits many small tokens. Buffer them before the file boundary,
        // and propagate flush errors before fsync/rename publishes the value.
        let mut buffered = BufWriter::with_capacity(64 * 1024, &mut file);
        serde_json::to_writer_pretty(&mut buffered, value)?;
        buffered.write_all(b"\n")?;
        buffered.flush()?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)?;
    sync_parent(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_large_atomic_serialization_preserves_the_old_value_and_allows_retry() {
        use serde::ser::{Error, SerializeStruct};
        struct FailAfterPayload;
        impl Serialize for FailAfterPayload {
            fn serialize<S: serde::Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                let mut record = serializer.serialize_struct("Injected", 2)?;
                record.serialize_field("payload", &"x".repeat(131072))?;
                Err(S::Error::custom("injected failure after buffered writes"))
            }
        }
        let path =
            std::env::temp_dir().join(format!("ecdlp-atomic-large-{}.json", std::process::id()));
        let first = serde_json::json!({"generation":1});
        atomic_json(&path, &first).unwrap();
        let old = fs::read(&path).unwrap();
        assert!(atomic_json(&path, &FailAfterPayload).is_err());
        assert_eq!(fs::read(&path).unwrap(), old);
        let next = serde_json::json!({"generation":2,"payload":"y".repeat(196608)});
        atomic_json(&path, &next).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap(),
            next
        );
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn locks_are_exclusive_and_released_without_deleting_the_lock_file() {
        let path = std::env::temp_dir().join(format!("ecdlp-lock-{}.lock", std::process::id()));
        let first = JobLock::acquire(&path).unwrap();
        assert!(JobLock::try_acquire(&path).unwrap().is_none());
        drop(first);
        assert!(JobLock::try_acquire(&path).unwrap().is_some());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn a_checkpoint_cannot_be_opened_by_different_solver_engines_at_once() {
        use ecdlp_core::curves::CurveId;
        let path =
            std::env::temp_dir().join(format!("ecdlp-checkpoint-lock-{}.bin", std::process::id()));
        let lock = lock_checkpoint(Some(&path)).unwrap();
        let group = crate::general::Group::for_curve(CurveId::Ecdlp36);
        let target = group.generator();
        assert!(crate::general::solve(
            CurveId::Ecdlp36,
            &target,
            crate::general::Options {
                threads: 1,
                dp_bits: 6,
                seed: 42,
                seconds: 1,
                max_points: 4,
                checkpoint: Some(&path)
            }
        )
        .is_err());
        assert!(crate::native::solve(
            CurveId::Ecdlp36,
            &target,
            crate::native::Options {
                threads: 1,
                dp_bits: 6,
                seed: 42,
                seconds: 1,
                max_points: 4,
                checkpoint: Some(&path),
                orbit: crate::native::Orbit::None
            }
        )
        .is_err());
        assert!(crate::wide::solve(
            crate::wide::G,
            crate::wide::Options {
                threads: 1,
                dp_bits: 6,
                seed: 42,
                seconds: 1,
                checkpoint: Some(&path)
            }
        )
        .is_err());
        drop(lock);
        assert!(lock_checkpoint(Some(&path)).unwrap().is_some());
        let mut lock_path = path.into_os_string();
        lock_path.push(".lock");
        fs::remove_file(PathBuf::from(lock_path)).unwrap();
    }
}
