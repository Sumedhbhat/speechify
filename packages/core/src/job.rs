use crate::asr::CancelToken;
use crate::Result;
use std::cell::Cell;
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};

pub struct Job<T> {
    result: Receiver<Result<T>>,
    stop: Cell<Option<CancelToken>>,
}

const LOST: &str = "The work stopped unexpectedly";

impl<T: Send + 'static> Job<T> {
    pub fn start(work: impl FnMut(&CancelToken) -> Result<T> + Send + 'static) -> Job<T> {
        Self::start_with(CancelToken::new(), work)
    }

    // Successive feeds share the token installed at stream start. Only an
    // abandoned job should cancel it, never one whose answer was collected.
    pub(crate) fn start_with(
        stop: CancelToken,
        mut work: impl FnMut(&CancelToken) -> Result<T> + Send + 'static,
    ) -> Job<T> {
        let (sender, result) = sync_channel(1);
        let flag = stop.clone();
        let span = tracing::Span::current();
        let dispatch = tracing::dispatcher::get_default(tracing::Dispatch::clone);
        std::thread::spawn(move || {
            let traced = || span.in_scope(|| work(&flag));
            let _ = sender.send(tracing::dispatcher::with_default(&dispatch, traced));
        });
        Job {
            result,
            stop: Cell::new(Some(stop)),
        }
    }

    pub fn poll(&self) -> Option<Result<T>> {
        match self.result.try_recv() {
            Ok(answer) => {
                self.stop.take();
                Some(answer)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(LOST.into())),
        }
    }

    pub fn wait(self) -> Result<T> {
        let answer = self.result.recv().unwrap_or_else(|_| Err(LOST.into()));
        self.stop.take();
        answer
    }
}

impl<T> std::fmt::Debug for Job<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Job")
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.cancel();
        }
    }
}
