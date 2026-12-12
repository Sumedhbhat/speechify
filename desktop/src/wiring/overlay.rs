use super::Desktop;
use crate::{diagnostics, shell};
use speechify_application::services::{Bar, Overlay};
use tauri::Emitter;

impl Overlay for Desktop {
    fn show(&mut self, bar: Bar) {
        diagnostics::event(
            "bar",
            match &bar {
                Bar::Idle => "idle",
                Bar::Listening { .. } => "listening",
                Bar::Processing => "processing",
                Bar::Done { .. } => "done",
                Bar::Card { .. } => "copy_card",
                Bar::Notice { error: true, .. } => "error_notice",
                Bar::Notice { .. } => "notice",
            },
        );
        shell::show_bar(&self.app, &bar);
        if matches!(bar, Bar::Done { .. } | Bar::Card { .. }) {
            let _ = self.app.emit("history-changed", ());
        }
    }
}
