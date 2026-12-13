use crate::Result;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};
use std::sync::Arc;

pub struct Job<T> {
    result: Receiver<Result<T>>,
    stop: Arc<AtomicBool>,
}

const LOST: &str = "The work stopped unexpectedly";

impl<T: Send + 'static> Job<T> {
    pub fn start(mut work: impl FnMut(&AtomicBool) -> Result<T> + Send + 'static) -> Job<T> {
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, result) = sync_channel(1);
        let flag = stop.clone();
        let span = tracing::Span::current();
        let dispatch = tracing::dispatcher::get_default(tracing::Dispatch::clone);
        std::thread::spawn(move || {
            let traced = || span.in_scope(|| work(&flag));
            let _ = sender.send(tracing::dispatcher::with_default(&dispatch, traced));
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
