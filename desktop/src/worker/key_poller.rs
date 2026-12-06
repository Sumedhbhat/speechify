use super::{lock, Shared, WorkerMessage};
use speechify_application::dictation::Event;
use speechify_application::shortcuts::{Edge, Key, Tracker};
use speechify_os::keys::Keyboard;
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(super) fn spawn(keys: Arc<Shared>) {
    std::thread::spawn(move || {
        let keyboard = crate::diagnostics::trace_duration("keyboard.reader.open", Keyboard::new);
        keys.keyboard_available.store(keyboard.available(), Ordering::Relaxed);
        #[cfg(target_os = "macos")]
        let mut keyboard = keyboard;
        #[cfg(target_os = "macos")]
        let mut access_checked = Instant::now();
        let mut previous = Vec::new();
        let mut revision = 0;
        let clock = Instant::now();
        let mut was_paused = false;
        loop {
            if keys.quitting.load(Ordering::Relaxed) {
                return;
            }
            #[cfg(target_os = "macos")]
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
}
