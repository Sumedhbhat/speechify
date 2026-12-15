use speechify_core::{Event, Feedback};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

pub const EVENT: &str = "speechify://event";

#[derive(Default)]
pub struct Bridge {
    remembered: Mutex<Remembered>,
}

#[derive(Default)]
struct Remembered {
    status: Option<Event>,
    finished: Option<Event>,
}

impl Bridge {
    fn remember(&self, event: &Event) {
        let mut remembered = self
            .remembered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let started = matches!(remembered.status, Some(Event::Ready));
        match event {
            Event::Heard(_) | Event::Cancelled => {}
            Event::Failed(_) if started => {}
            Event::Finished(_) => remembered.finished = Some(event.clone()),
            _ => remembered.status = Some(event.clone()),
        }
    }
}

#[tauri::command]
pub fn replay(bridge: State<'_, Bridge>) -> Vec<Event> {
    let remembered = bridge
        .remembered
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    remembered.finished.iter().chain(&remembered.status).cloned().collect()
}

pub struct WindowFeedback(pub AppHandle);

impl Feedback for WindowFeedback {
    fn report(&mut self, event: Event) {
        self.0.state::<Bridge>().remember(&event);
        let _ = self.0.emit(EVENT, &event);
    }
}
