use crate::models::SpeechStatus;
use speechify_application::app::Bar;
use speechify_application::hotkey::{Bind, Edge, Key, Tracker};
use speechify_application::library::Library;
use speechify_application::models::Downloads;
use speechify_application::session::Event;
use speechify_os::keys::Keyboard;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub enum WorkerMessage {
    Input(Event),
    Reload,
    ModelDownloaded,
    Teacher,
    StartupToggle,
    Quit,
}

const PAUSE_LIMIT: Duration = Duration::from_secs(30);

struct QueuedMessage {
    message: WorkerMessage,
    queued_at: Instant,
    occurred_at: Instant,
}

pub struct Shared {
    message_sender: Mutex<Sender<QueuedMessage>>,
    pub library: Library,
    tracker: Mutex<Option<Tracker>>,
    binding_revision: AtomicUsize,
    /// Settings is recording a new shortcut: the keys are for it, not for
    /// dictation. Expires on its own so a closed page cannot leave every
    /// shortcut switched off.
    shortcuts_paused_until: Mutex<Option<Instant>>,
    pub speech: Arc<Mutex<SpeechStatus>>,
    pub teacher_running: AtomicBool,
    pub quitting: Arc<AtomicBool>,
    exiting: AtomicBool,
    stopped: (Mutex<bool>, Condvar),
    queued_inputs: AtomicUsize,
    pub downloads: Downloads,
    pub runtime_dir: PathBuf,
    pub keyboard_available: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Shared {
    pub fn send(&self, message_to_send: WorkerMessage) {
        self.send_from(message_to_send, Instant::now());
    }

    fn send_from(&self, message_to_send: WorkerMessage, occurred_at: Instant) {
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

    pub fn pause_shortcuts(&self, paused: bool) {
        *lock(&self.shortcuts_paused_until) = paused.then(|| Instant::now() + PAUSE_LIMIT);
    }

    fn shortcuts_paused(&self) -> bool {
        lock(&self.shortcuts_paused_until).is_some_and(|until| Instant::now() < until)
    }

    pub fn rebind(&self) -> speechify_application::Result<()> {
        let tracker = Tracker::new(&self.library.settings().hotkeys)?;
        let previous_tracker = lock(&self.tracker).replace(tracker);
        // The new tracker waits for held keys to be let go without reporting
        // it, so a shortcut held now must not be left down.
        for bind in previous_tracker.as_ref().map(Tracker::down).unwrap_or_default() {
            self.send(WorkerMessage::Input(Event::Up(bind)));
        }
        self.binding_revision.fetch_add(1, Ordering::Release);
        Ok(())
    }
}

pub fn start(app: AppHandle) -> Result<Arc<Shared>, Box<dyn std::error::Error>> {
    let library = crate::startup::library(&app)?;
    let (message_sender, message_receiver) = channel();
    // The key reader is tied to the thread that creates it, so this one only
    // answers "can we read keys at all?".
    let keyboard_available = crate::diagnostics::trace_duration("keyboard.open", || Keyboard::new().available());
    crate::diagnostics::event("keyboard.available", if keyboard_available { "yes" } else { "no" });
    let shared = Arc::new(Shared {
        message_sender: Mutex::new(message_sender),
        library,
        tracker: Mutex::new(None),
        binding_revision: AtomicUsize::new(0),
        shortcuts_paused_until: Mutex::new(None),
        speech: Arc::new(Mutex::new(SpeechStatus::default())),
        teacher_running: AtomicBool::new(false),
        quitting: Arc::new(AtomicBool::new(false)),
        exiting: AtomicBool::new(false),
        stopped: (Mutex::new(false), Condvar::new()),
        queued_inputs: AtomicUsize::new(0),
        downloads: Downloads::default(),
        runtime_dir: crate::startup::runtime_dir(&app),
        keyboard_available: AtomicBool::new(keyboard_available),
    });
    let _ = shared.rebind();

    let keys = shared.clone();
    std::thread::spawn(move || {
        let mut keyboard = crate::diagnostics::trace_duration("keyboard.reader.open", Keyboard::new);
        keys.keyboard_available.store(keyboard.available(), Ordering::Relaxed);
        let mut access_checked = Instant::now();
        let mut previous = Vec::new();
        let mut revision = 0;
        let clock = Instant::now();
        let mut was_paused = false;
        loop {
            if keys.quitting.load(Ordering::Relaxed) {
                return;
            }
            if access_checked.elapsed() >= Duration::from_secs(1) {
                let available = keyboard.refresh_access();
                let previous_access = keys.keyboard_available.swap(available, Ordering::Relaxed);
                if previous_access != available {
                    crate::diagnostics::event("keyboard.access", if available { "granted" } else { "denied" });
                    previous.clear();
                    let _ = keys.rebind();
                    if !available {
                        // Revoking keyboard access must not leave a held
                        // recording running with no way to observe key-up.
                        keys.send(WorkerMessage::Input(Event::BarCancel));
                    }
                }
                access_checked = Instant::now();
            }
            if !keyboard.available() {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            std::thread::sleep(Duration::from_millis(12));
            // While paused every key reads as up, which also ends a held
            // dictation. Keys still down when it ends were for the recorder.
            let paused = keys.shortcuts_paused();
            if was_paused && !paused {
                if let Some(tracker) = lock(&keys.tracker).as_mut() {
                    tracker.hold_off();
                }
                keys.binding_revision.fetch_add(1, Ordering::Release);
            }
            was_paused = paused;
            let names = if paused { Vec::new() } else { keyboard.pressed() };
            let current_revision = keys.binding_revision.load(Ordering::Acquire);
            let settling = lock(&keys.tracker).as_ref().is_some_and(Tracker::settling);
            if names == previous && current_revision == revision && !settling {
                continue;
            }
            revision = current_revision;
            previous.clone_from(&names);
            let pressed: BTreeSet<Key> = names.iter().map(|name| Key::from_name(name)).collect();
            let edges = lock(&keys.tracker)
                .as_mut()
                .map(|tracker| tracker.update(&pressed, clock.elapsed().as_millis() as u64))
                .unwrap_or_default();
            for (edge, at) in edges {
                let event = match edge {
                    Edge::Down(bind) => Event::Down(bind),
                    Edge::Up(bind) => Event::Up(bind),
                    Edge::Released => Event::Released,
                };
                keys.send_from(WorkerMessage::Input(event), clock + Duration::from_millis(at));
            }
        }
    });

    let state = shared.clone();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut controller = match crate::startup::controller(&app, &state) {
                Ok(controller) => controller,
                Err(error) => {
                    let mut status = lock(&state.speech);
                    status.ready = false;
                    status.error = error;
                    return;
                }
            };
            controller.preload();
            if controller.apply_retention() {
                let _ = app.emit("history-changed", ());
            }
            let mut last_retention_check = Instant::now();
            let mut last_unload_check = Instant::now();
            let mut last_recording_tick = Instant::now();
            // Shortcuts received while a blocking operation runs cannot describe
            // the present key state. Never replay them as a new recording.
            let mut accept_after = Instant::now();
            let mut reload = false;
            let mut model_downloaded = false;
            loop {
                if state.quitting.load(Ordering::SeqCst) {
                    break;
                }
                if (reload || model_downloaded) && controller.is_idle() {
                    if controller.apply_retention() {
                        let _ = app.emit("history-changed", ());
                    }
                    if model_downloaded {
                        controller.preload();
                        model_downloaded = false;
                    } else {
                        controller.reload();
                    }
                    reload = false;
                    accept_after = Instant::now();
                }
                let review = match message_receiver.recv_timeout(Duration::from_millis(100)) {
                    Ok(QueuedMessage {
                        message: WorkerMessage::Input(event),
                        queued_at,
                        occurred_at,
                    }) => {
                        state.queued_inputs.fetch_sub(1, Ordering::SeqCst);
                        if queued_at >= accept_after || matches!(event, Event::Up(_)) {
                            let was_idle = controller.is_idle();
                            let began = Instant::now();
                            let input_age_ms = occurred_at.elapsed().as_millis() as u64;
                            crate::diagnostics::trace_duration("input.handle", || {
                                controller.handle_with_input_age(event, input_age_ms)
                            });
                            if controller.is_idle() && (!was_idle || began.elapsed() >= Duration::from_millis(100)) {
                                accept_after = Instant::now();
                            }
                        } else if matches!(
                            event,
                            Event::BarClick | Event::Down(Bind::PushToTalk | Bind::HandsFree | Bind::Command)
                        ) {
                            crate::diagnostics::event("input.stale", "discarded");
                            crate::shell::show_bar(
                                &app,
                                &Bar::Notice {
                                    message: "Speechify was busy. Try the shortcut again.".into(),
                                    error: false,
                                    undo: false,
                                },
                            );
                        }
                        None
                    }
                    Ok(QueuedMessage {
                        message: WorkerMessage::Quit,
                        ..
                    }) => break,
                    Ok(QueuedMessage {
                        message: WorkerMessage::StartupToggle,
                        ..
                    }) => {
                        controller.handle(Event::BarClick);
                        None
                    }
                    Ok(QueuedMessage {
                        message: WorkerMessage::Reload,
                        ..
                    }) => {
                        reload = true;
                        None
                    }
                    Ok(QueuedMessage {
                        message: WorkerMessage::ModelDownloaded,
                        ..
                    }) => {
                        model_downloaded = true;
                        None
                    }
                    Ok(QueuedMessage {
                        message: WorkerMessage::Teacher,
                        ..
                    }) => Some(true),
                    Err(RecvTimeoutError::Timeout) => {
                        if !controller.is_idle() {
                            None
                        } else if last_unload_check.elapsed() >= Duration::from_secs(1) {
                            last_unload_check = Instant::now();
                            controller.release_if_unused();
                            None
                        } else if last_retention_check.elapsed() > Duration::from_secs(60) {
                            last_retention_check = Instant::now();
                            if controller.apply_retention() {
                                let _ = app.emit("history-changed", ());
                            }
                            Some(false)
                        } else {
                            None
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                if last_recording_tick.elapsed() >= Duration::from_millis(100)
                    && !controller.is_idle()
                    && state.queued_inputs.load(Ordering::SeqCst) == 0
                {
                    controller.handle(Event::Tick);
                    last_recording_tick = Instant::now();
                    if controller.is_idle() {
                        accept_after = Instant::now();
                    }
                }
                if let Some(forced) = review {
                    state.teacher_running.store(true, Ordering::Relaxed);
                    let result = if state.queued_inputs.load(Ordering::SeqCst) == 0 {
                        controller.review_if_due(forced, &|| {
                            state.queued_inputs.load(Ordering::SeqCst) == 0 && !state.quitting.load(Ordering::SeqCst)
                        })
                    } else {
                        None
                    };
                    controller.engines.release_teacher();
                    if result.is_some() {
                        accept_after = Instant::now();
                    }
                    state.teacher_running.store(false, Ordering::Relaxed);
                    if let Some(result) = result {
                        let payload = match result {
                            Ok(report) => serde_json::json!({ "report": report, "error": "" }),
                            Err(error) => serde_json::json!({ "report": null, "error": error }),
                        };
                        let _ = app.emit("teacher-finished", payload);
                        let _ = app.emit("history-changed", ());
                    } else if forced {
                        let _ = app.emit(
                            "teacher-finished",
                            serde_json::json!({ "report": null, "error": "Finish dictating first, then try again." }),
                        );
                    }
                }
            }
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
    Ok(shared)
}
