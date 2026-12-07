//! Keep computation on its owning thread while the uploader waits for durable ACKs.
use super::*;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
type Work = (Vec<Walk>, u64);
type Message = std::result::Result<Work, String>;
pub(super) struct Producer {
    receiver: Option<Receiver<Message>>,
    stop: Arc<AtomicBool>,
    global_stop: Arc<AtomicBool>,
    deadline: Instant,
    thread: Option<thread::JoinHandle<std::result::Result<(), String>>>,
}
impl Producer {
    pub fn new(
        context: Context,
        backend: Backend,
        device: usize,
        threads: u32,
        flush_ms: u64,
        deadline: Instant,
        global_stop: Arc<AtomicBool>,
    ) -> Result<Self> {
        // Two buffered batches plus the uploader's one pending batch. Once
        // full, send blocks the producer before it launches more device work.
        let (sender, receiver) = mpsc::sync_channel(2);
        let stop = Arc::new(AtomicBool::new(false));
        let (producer_stop, signal) = (stop.clone(), global_stop.clone());
        let handle = thread::Builder::new()
            .name(format!("ecdlp-compute-{device}"))
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    compute(
                        &context,
                        backend,
                        device,
                        threads,
                        flush_ms,
                        deadline,
                        &producer_stop,
                        &signal,
                        &sender,
                    )
                }))
                .map_err(|_| "compute producer panicked".to_owned())
                .and_then(|r| r.map_err(|e| e.to_string()));
                if let Err(error) = &result {
                    let _ = sender.send(Err(error.clone()));
                }
                result
            })?;
        Ok(Self {
            receiver: Some(receiver),
            stop,
            global_stop,
            deadline,
            thread: Some(handle),
        })
    }
    pub fn next(&self) -> Result<Option<Work>> {
        loop {
            if self.global_stop.load(Ordering::Relaxed) || Instant::now() >= self.deadline {
                return Ok(None);
            }
            match self
                .receiver
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_millis(100))
            {
                Ok(Ok(work)) => return Ok(Some(work)),
                Ok(Err(error)) => return Err(error.into()),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }
    pub fn finish(&mut self) -> Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        drop(self.receiver.take());
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| "compute producer panicked while stopping")?
                .map_err(|e| e.into())
        } else {
            Ok(())
        }
    }
}
impl Drop for Producer {
    fn drop(&mut self) {
        // Disconnect before joining: the producer may be blocked by backpressure.
        if let Err(error) = self.finish() {
            eprintln!("Compute producer failed while stopping: {error}");
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn compute(
    context: &Context,
    backend: Backend,
    device: usize,
    threads: u32,
    flush_ms: u64,
    deadline: Instant,
    stop: &AtomicBool,
    global_stop: &AtomicBool,
    sender: &SyncSender<Message>,
) -> Result<()> {
    let mut generator = Generator::new(context, backend, device, threads)?;
    let validator = Validator::new(&context.reference);
    let mask = (1u32 << context.manifest.job.dp_bits) - 1;
    while !stop.load(Ordering::Relaxed)
        && !global_stop.load(Ordering::Relaxed)
        && Instant::now() < deadline
    {
        let (mut records, mut ops) = (Vec::new(), 0u64);
        let flush = Instant::now();
        loop {
            let (batch, count) = generator.next()?;
            ops = ops
                .checked_add(count)
                .ok_or("worker operation counter overflow")?;
            records.extend(batch);
            if records.len() >= 256
                || flush.elapsed() >= Duration::from_millis(flush_ms)
                || stop.load(Ordering::Relaxed)
                || global_stop.load(Ordering::Relaxed)
                || Instant::now() >= deadline
            {
                break;
            }
        }
        if records
            .iter()
            .any(|w| !validator.valid(*w) || w.x.0[0] & mask != 0)
        {
            return Err("worker generated an invalid endpoint".into());
        }
        if records.is_empty() {
            if sender.send(Ok((records, ops))).is_err() {
                break;
            }
        } else {
            for (i, chunk) in records.chunks(store::MAX_RECORDS).enumerate() {
                if sender
                    .send(Ok((chunk.to_vec(), if i == 0 { ops } else { 0 })))
                    .is_err()
                {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}
