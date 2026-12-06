use crate::worker::Shared;
use speechify_application::services::Bar;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(windows))]
mod other;
mod pointer;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub use self::macos::bar_never_activates;
#[cfg(not(windows))]
use self::other as platform;
#[cfg(windows)]
use self::windows as platform;
use platform::bar_visible;
pub use pointer::{track_bar, BarHit};

const MARGIN: f64 = 14.0;

fn bar_size(bar: &Bar) -> (f64, f64) {
    match bar {
        Bar::Idle => (220.0, 48.0),
        Bar::Listening { .. } | Bar::Processing | Bar::Done { .. } => (260.0, 64.0),
        Bar::Notice { .. } => (440.0, 132.0),
        Bar::Card { .. } => (440.0, 300.0),
    }
}

pub fn place_bar(app: &AppHandle, bar: &Bar) {
    let Some(window) = app.get_webview_window("bar") else {
        return;
    };
    let always = app
        .try_state::<Arc<Shared>>()
        .is_none_or(|shared| shared.library.settings().show_bar_always);
    if *bar == Bar::Idle && !always {
        bar_visible(&window, false);
        return;
    }
    let (width, height) = bar_size(bar);
    let _ = window.set_size(LogicalSize::new(width, height));
    // A hidden window may report no current monitor; use the primary one then.
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let (left, top) = (area.position.x as f64 / scale, area.position.y as f64 / scale);
        let (area_width, area_height) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
        let _ = window.set_position(LogicalPosition::new(
            left + (area_width - width) / 2.0,
            top + area_height - height - MARGIN,
        ));
    }
    bar_visible(&window, true);
}
pub fn show_bar(app: &AppHandle, bar: &Bar) {
    place_bar(app, bar);
    let _ = app.emit("bar", bar);
}
