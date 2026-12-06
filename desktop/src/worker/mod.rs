use crate::wiring::SpeechStatus;
use queue::QueuedMessage;
use speechify_application::dictation::Event;
use speechify_application::library::Library;
use speechify_application::models::Downloads;
use speechify_application::shortcuts::Tracker;
use speechify_os::keys::Keyboard;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::AppHandle;

mod idle;
mod input;
mod key_poller;
mod queue;
mod reload;
mod run;
mod startup_toggle;
mod teacher;

pub enum WorkerMessage {
    Input(Event),
    Reload,
    Teacher,
    StartupToggle,
    Quit,
}

const PAUSE_LIMIT: Duration = Duration::from_secs(30);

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
    let library = crate::wiring::library(&app)?;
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
        runtime_dir: crate::wiring::runtime_dir(&app),
        keyboard_available: AtomicBool::new(keyboard_available),
    });
    let _ = shared.rebind();
    key_poller::spawn(shared.clone());
    run::spawn(app, shared.clone(), message_receiver);
    Ok(shared)
}
