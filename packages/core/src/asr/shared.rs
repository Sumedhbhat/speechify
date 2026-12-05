use super::{Heard, Hint, Recognizer, Streamed};
use crate::Result;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

pub struct Shared<R> {
    inner: Arc<Mutex<R>>,
    name: String,
    /// Known without the lock, which a stream on another thread may hold.
    streams: bool,
}

impl<R: Recognizer> Shared<R> {
    pub fn new(recognizer: R) -> Shared<R> {
        Shared {
            name: recognizer.name().to_string(),
            streams: recognizer.streams(),
            inner: Arc::new(Mutex::new(recognizer)),
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, R> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn wait_alone(&self, wait: Duration) -> bool {
        let deadline = std::time::Instant::now() + wait;
        while Arc::strong_count(&self.inner) > 1 {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

impl<R> Clone for Shared<R> {
    fn clone(&self) -> Shared<R> {
        Shared {
            inner: self.inner.clone(),
            name: self.name.clone(),
            streams: self.streams,
        }
    }
}

impl<R: Recognizer + Send + 'static> Recognizer for Shared<R> {
    fn transcribe(&mut self, audio: &[f32], hint: &Hint) -> Result<String> {
        self.lock().transcribe(audio, hint)
    }
    fn transcribe_until(&mut self, audio: &[f32], hint: &Hint, stop: &AtomicBool) -> Result<String> {
        self.lock().transcribe_until(audio, hint, stop)
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn detect(&mut self, audio: &[f32], threshold: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
        self.lock().detect(audio, threshold)
    }
    fn heard(&self) -> Vec<Heard> {
        self.lock().heard()
    }
    fn share(&mut self) -> Option<Box<dyn Recognizer + Send>> {
        Some(Box::new(self.clone()))
    }
    fn busy(&self) -> bool {
        matches!(self.inner.try_lock(), Err(std::sync::TryLockError::WouldBlock))
    }
    fn streams(&self) -> bool {
        self.streams
    }
    fn stream_start(&mut self, hint: &Hint, stop: &AtomicBool) -> Result<()> {
        // `stop` is read under the lock, so a cancelled job cannot start
        // after a newer recording has begun its own stream.
        self.lock().stream_start(hint, stop)
    }
    fn stream_feed(&mut self, audio: &[f32], stop: &AtomicBool) -> Result<Streamed> {
        self.lock().stream_feed(audio, stop)
    }
    fn stream_end(&mut self, stop: &AtomicBool) -> Result<Streamed> {
        self.lock().stream_end(stop)
    }
}
