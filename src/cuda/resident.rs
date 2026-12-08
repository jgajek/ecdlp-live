//! Bounded process-local resources, with one constructor per resident key.
//! Failed construction remains retryable. Construction on different keys can
//! proceed concurrently, and uncached overflow preserves the old behavior.
use crate::Result;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

type Slot<T> = Arc<Mutex<Option<Arc<T>>>>;
pub(super) struct Resident<T> {
    slots: Mutex<HashMap<usize, Slot<T>>>,
    capacity: usize,
}
impl<T> Resident<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            slots: Mutex::new(HashMap::new()),
            capacity,
        }
    }
    pub fn get(&self, key: usize, create: impl FnOnce() -> Result<T>) -> Result<Arc<T>> {
        let slot = {
            let mut slots = self
                .slots
                .lock()
                .map_err(|_| "CUDA resident registry poisoned")?;
            if let Some(slot) = slots.get(&key) {
                Some(slot.clone())
            } else if slots.len() < self.capacity {
                let slot = Arc::new(Mutex::new(None));
                slots.insert(key, slot.clone());
                Some(slot)
            } else {
                None
            }
        };
        // Never hold the registry lock while opening a context or compiling.
        let Some(slot) = slot else {
            return Ok(Arc::new(create()?));
        };
        let mut value = slot.lock().map_err(|_| "CUDA resident resource poisoned")?;
        if let Some(value) = &*value {
            return Ok(value.clone());
        }
        let created = Arc::new(create()?);
        *value = Some(created.clone());
        Ok(created)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    };
    use std::time::Duration;

    #[test]
    fn concurrent_clients_share_one_resource_across_dropped_job_handles() {
        let resident = Resident::new(16);
        let builds = AtomicUsize::new(0);
        let values = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..32)
                .map(|_| {
                    scope.spawn(|| {
                        resident
                            .get(3, || {
                                builds.fetch_add(1, Ordering::SeqCst);
                                Ok(vec![1, 2, 3])
                            })
                            .unwrap()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        assert!(values.iter().all(|v| Arc::ptr_eq(v, &values[0])));
        let old = Arc::downgrade(&values[0]);
        drop(values);
        let again = resident
            .get(3, || panic!("a new assignment must reuse the resource"))
            .unwrap();
        assert!(Arc::ptr_eq(&old.upgrade().unwrap(), &again));
    }

    #[test]
    fn failed_construction_retries_and_capacity_overflow_still_works() {
        let resident = Resident::new(1);
        assert!(resident
            .get(0, || Err("temporary creation failure".into()))
            .is_err());
        let retained = resident.get(0, || Ok(17)).unwrap();
        assert_eq!(*retained, 17);
        let first = resident.get(1, || Ok(23)).unwrap();
        let next = resident.get(1, || Ok(29)).unwrap();
        assert_eq!((*first, *next), (23, 29));
        assert!(!Arc::ptr_eq(&first, &next));
        assert!(Arc::ptr_eq(
            &resident.get(0, || panic!("resident value lost")).unwrap(),
            &retained
        ));
        assert_eq!(resident.slots.lock().unwrap().len(), 1);
    }

    #[test]
    fn different_devices_can_initialize_concurrently() {
        let resident = Resident::new(16);
        let (started_tx, started_rx) = mpsc::channel();
        let (release0_tx, release0_rx) = mpsc::channel();
        let (release1_tx, release1_rx) = mpsc::channel();
        std::thread::scope(|scope| {
            let start = |key, release: mpsc::Receiver<()>| {
                let started = started_tx.clone();
                let resident = &resident;
                scope.spawn(move || {
                    resident
                        .get(key, || {
                            started.send(key).unwrap();
                            // A bounded wait makes a registry-lock regression fail,
                            // rather than deadlocking the test runner indefinitely.
                            release
                                .recv_timeout(Duration::from_secs(5))
                                .map_err(|_| "constructor serialized")?;
                            Ok(key)
                        })
                        .map_err(|e| e.to_string())
                })
            };
            let first = start(0, release0_rx);
            let second = start(1, release1_rx);
            let a = started_rx.recv_timeout(Duration::from_secs(2));
            let b = started_rx.recv_timeout(Duration::from_secs(2));
            let _ = release0_tx.send(());
            let _ = release1_tx.send(());
            let first = first.join().unwrap();
            let second = second.join().unwrap();
            assert_ne!(a.unwrap(), b.unwrap());
            assert_eq!(*first.unwrap(), 0);
            assert_eq!(*second.unwrap(), 1);
        });
    }

    #[test]
    fn a_panicked_constructor_does_not_poison_other_devices() {
        let resident = Resident::<u32>::new(16);
        assert!(std::panic::catch_unwind(|| {
            let _ = resident.get(0, || panic!("test driver constructor panic"));
        })
        .is_err());
        assert!(resident.get(0, || Ok(7)).is_err());
        assert_eq!(*resident.get(1, || Ok(9)).unwrap(), 9);
    }
}
