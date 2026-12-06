use super::platform::bar_pass_through;
use speechify_application::pointer::{self, Seen};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct BarHit(Mutex<Vec<pointer::Area>>);

impl BarHit {
    pub fn set(&self, areas: Vec<pointer::Area>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = areas;
    }

    fn seen(&self, pointer: (f64, f64), origin: (f64, f64), scale: f64) -> Seen {
        let areas = self.0.lock().unwrap_or_else(|e| e.into_inner());
        Seen::Pointer {
            clickable: pointer::over(&areas, pointer, origin, scale),
            on_pill: pointer::over(&areas[..areas.len().min(1)], pointer, origin, scale),
        }
    }
}

const TRACK_EVERY: Duration = Duration::from_millis(40);
const TRACK_HIDDEN: Duration = Duration::from_millis(250);

pub fn track_bar(app: &AppHandle) {
    if speechify_os::is_wayland() {
        return;
    }
    app.manage(BarHit::default());
    let app = app.clone();
    let _ = std::thread::Builder::new().name("bar-pointer".into()).spawn(move || {
        let mut tracker = pointer::Tracker::default();
        let mut wait = TRACK_EVERY;
        loop {
            std::thread::sleep(wait);
            let Some(window) = app.get_webview_window("bar") else {
                continue;
            };
            let seen = if !window.is_visible().unwrap_or(false) {
                Seen::Hidden
            } else if let (Ok(cursor), Ok(origin), Ok(scale)) =
                (app.cursor_position(), window.outer_position(), window.scale_factor())
            {
                let origin = (origin.x as f64, origin.y as f64);
                app.state::<BarHit>().seen((cursor.x, cursor.y), origin, scale)
            } else {
                Seen::Unknown
            };
            wait = if seen == Seen::Hidden { TRACK_HIDDEN } else { TRACK_EVERY };
            if let Some(change) = tracker.update(seen) {
                bar_pass_through(&window, change.pass_through);
                if let Some(hover) = change.hover {
                    let _ = app.emit_to("bar", "bar-hover", hover);
                }
            }
        }
    });
}
