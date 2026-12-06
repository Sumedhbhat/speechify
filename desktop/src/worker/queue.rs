use super::{lock, Shared, WorkerMessage};
use speechify_application::dictation::Event;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::AppHandle;

pub(super) struct QueuedMessage {
    pub(super) message: WorkerMessage,
    pub(super) queued_at: Instant,
    pub(super) occurred_at: Instant,
}

impl Shared {
    pub fn send(&self, message_to_send: WorkerMessage) {
        self.send_from(message_to_send, Instant::now());
    }

    pub(super) fn send_from(&self, message_to_send: WorkerMessage, occurred_at: Instant) {
        let input = matches!(message_to_send, WorkerMessage::Input(_));
        if let WorkerMessage::Input(event) = &message_to_send {
            if !matches!(event, Event::Tick) {
                // Events contain binding names, never the raw keys being typed.
                crate::diagnostics::event("input.queued", &format!("{event:?}"));
            }
        }
        if input {
            // Count queued input rather than resetting a flag at review start:
            // a start already in the channel must also interrupt the review.
            self.queued_inputs.fetch_add(1, Ordering::SeqCst);
        }
        if lock(&self.message_sender)
            .send(QueuedMessage {
                message: message_to_send,
                queued_at: Instant::now(),
                occurred_at,
            })
            .is_err()
        {
            if input {
                self.queued_inputs.fetch_sub(1, Ordering::SeqCst);
            }
            let mut status = lock(&self.speech);
            status.ready = false;
            status.error = "The dictation worker stopped. Restart Speechify to continue.".into();
        }
    }

    pub fn quit(&self, app: &AppHandle) {
        crate::diagnostics::event("app.quit", "worker_requested");
        self.quitting.store(true, Ordering::SeqCst);
        // Let the owning thread close the microphone and restore system sound
        // before exiting. If it has already stopped, its resources are gone.
        if lock(&self.message_sender)
            .send(QueuedMessage {
                message: WorkerMessage::Quit,
                queued_at: Instant::now(),
                occurred_at: Instant::now(),
            })
            .is_err()
        {
            app.exit(0);
        }
    }

    /// Stops the worker and waits until it has dropped the speech models.
    ///
    /// ggml's Metal backend asserts at process exit that no GPU buffers are
    /// left (`GGML_ASSERT([rsets->data count] == 0)` in a static destructor).
    /// A model still loaded then aborts the process, and macOS reports the
    /// quit as a crash. Quits that skip `quit` (Dock › Quit, logging out, an
    /// installer's or script's quit Apple event, an update's restart) all
    /// reach `RunEvent::Exit` first, which calls this.
    pub fn release_for_exit(&self, wait: Duration) {
        self.exiting.store(true, Ordering::SeqCst);
        self.quitting.store(true, Ordering::SeqCst);
        let _ = lock(&self.message_sender).send(QueuedMessage {
            message: WorkerMessage::Quit,
            queued_at: Instant::now(),
            occurred_at: Instant::now(),
        });
        let (stopped, signal) = &self.stopped;
        let (stopped, _) = signal
            .wait_timeout_while(lock(stopped), wait, |stopped| !*stopped)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        crate::diagnostics::event("app.release_models", if *stopped { "released" } else { "timed out" });
    }
}
