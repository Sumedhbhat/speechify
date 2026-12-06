use crate::Result;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};
use std::sync::Arc;

pub struct Job<T> {
    result: Receiver<Result<T>>,
    stop: Arc<AtomicBool>,
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
const LOST: &str = "The work stopped unexpectedly";

impl<T: Send + 'static> Job<T> {
    pub fn start(work: impl FnOnce(&AtomicBool) -> Result<T> + Send + 'static) -> Job<T> {
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, result) = sync_channel(1);
        let flag = stop.clone();
        std::thread::spawn(move || {
            let _ = sender.send(work(&flag));
        });
        Job { result, stop }
    }

    pub fn poll(&self) -> Option<Result<T>> {
        match self.result.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(LOST.into())),
        }
    }

    pub fn wait(self) -> Result<T> {
        self.result.recv().unwrap_or_else(|_| Err(LOST.into()))
    }
}

impl<T> std::fmt::Debug for Job<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Job")
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
