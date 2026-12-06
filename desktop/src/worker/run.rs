use super::queue::QueuedMessage;
use super::{idle, input, lock, reload, startup_toggle, teacher, Shared, WorkerMessage};
use crate::wiring::DictationController;
use speechify_application::dictation::Event;
use speechify_application::services::Bar;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub(super) struct Worker<'a> {
    pub(super) app: &'a AppHandle,
    pub(super) state: &'a Shared,
    pub(super) controller: DictationController,
    pub(super) last_retention_check: Instant,
    pub(super) last_recording_tick: Instant,
    // Shortcuts received while a blocking operation runs cannot describe
    // the present key state. Never replay them as a new recording.
    pub(super) accept_after: Instant,
    pub(super) reload: bool,
}

pub(super) fn spawn(app: AppHandle, state: Arc<Shared>, message_receiver: Receiver<QueuedMessage>) {
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut controller = match crate::wiring::controller(&app, &state) {
                Ok(controller) => controller,
                Err(error) => {
                    let mut status = lock(&state.speech);
                    status.ready = false;
                    status.error = error;
                    return;
                }
            };
            let settings = controller.settings();
            controller.engines.preload(&settings);
            if controller.apply_retention() {
                let _ = app.emit("history-changed", ());
            }
            let worker = Worker {
                app: &app,
                state: &state,
                controller,
                last_retention_check: Instant::now(),
                last_recording_tick: Instant::now(),
                accept_after: Instant::now(),
                reload: false,
            };
            run(worker, &message_receiver);
        }));
        state.teacher_running.store(false, Ordering::Relaxed);
        *lock(&state.stopped.0) = true;
        state.stopped.1.notify_all();
        if state.quitting.load(Ordering::SeqCst) {
            crate::diagnostics::event("worker", "shutdown_complete");
            if !state.exiting.load(Ordering::SeqCst) {
                app.exit(0);
            }
        } else if result.is_err() {
            crate::diagnostics::event("worker", "panicked");
            let message = "The dictation worker stopped. Restart Speechify to continue.";
            {
                let mut status = lock(&state.speech);
                status.ready = false;
                status.error = message.into();
            }
            crate::shell::show_bar(
                &app,
                &Bar::Notice {
                    message: message.into(),
                    error: true,
                    undo: false,
                },
            );
        }
    });
}

fn run(mut worker: Worker, message_receiver: &Receiver<QueuedMessage>) {
    loop {
        if worker.state.quitting.load(Ordering::SeqCst) {
            break;
        }
        if worker.reload && worker.controller.is_idle() {
            reload::apply(&mut worker);
        }
        let review = match message_receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(QueuedMessage {
                message,
                queued_at,
                occurred_at,
            }) => match message {
                WorkerMessage::Input(event) => input::handle(&mut worker, event, queued_at, occurred_at),
                WorkerMessage::Quit => break,
                WorkerMessage::StartupToggle => startup_toggle::handle(&mut worker),
                WorkerMessage::Reload => reload::handle(&mut worker),
                WorkerMessage::Teacher => teacher::handle(),
            },
            Err(RecvTimeoutError::Timeout) => idle::handle(&mut worker),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if worker.last_recording_tick.elapsed() >= Duration::from_millis(100)
            && !worker.controller.is_idle()
            && worker.state.queued_inputs.load(Ordering::SeqCst) == 0
        {
            worker.controller.handle(Event::Tick);
            worker.last_recording_tick = Instant::now();
            if worker.controller.is_idle() {
                worker.accept_after = Instant::now();
            }
        }
        if let Some(forced) = review {
            teacher::review(&mut worker, forced);
        }
    }
}
