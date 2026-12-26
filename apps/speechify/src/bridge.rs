use serde::Serialize;
use speechify_core::{Event, Feedback};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use ts_rs::TS;

pub const EVENT: &str = "speechify://event";

#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub struct Numbered {
    #[ts(type = "number")]
    pub seq: u64,
    pub event: Event,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct Snapshot {
    #[ts(type = "number")]
    pub seq: u64,
    pub events: Vec<Event>,
}

#[derive(Default)]
pub struct Bridge {
    state: Mutex<Remembered>,
}

#[derive(Default)]
struct Remembered {
    seq: u64,
    status: Option<Event>,
    live: Option<Event>,
    finished: Option<Event>,
    timing: Option<Event>,
    polishing: Option<Event>,
    notice: Option<Event>,
    failure: Option<Event>,
}

impl Remembered {
    fn remember(&mut self, event: &Event) {
        let started = matches!(self.status, Some(Event::Ready));
        match event {
            Event::Heard(_) => {
                self.end_dictation();
                self.notice = None;
                self.live = Some(event.clone());
            }
            Event::Cancelled => self.end_dictation(),
            Event::Polishing => self.polishing = Some(event.clone()),
            Event::Unpolished(_) => self.notice = Some(event.clone()),
            Event::Timed(_) => self.timing = Some(event.clone()),
            Event::Failed(_) if started => {
                self.end_dictation();
                self.failure = Some(event.clone());
            }
            Event::Finished(_) => {
                self.end_dictation();
                self.timing = None;
                self.finished = Some(event.clone());
            }
            _ => self.status = Some(event.clone()),
        }
    }

    fn end_dictation(&mut self) {
        self.live = None;
        self.polishing = None;
        self.failure = None;
    }

    fn snapshot(&self) -> Snapshot {
        let events = [
            &self.finished,
            &self.notice,
            &self.timing,
            &self.status,
            &self.live,
            &self.polishing,
            &self.failure,
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
        Snapshot { seq: self.seq, events }
    }
}

impl Bridge {
    fn lock(&self) -> MutexGuard<'_, Remembered> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "Tauri passes managed state by value")]
pub fn replay(bridge: State<'_, Bridge>) -> Snapshot {
    bridge.lock().snapshot()
}

pub struct WindowFeedback<R: Runtime>(pub AppHandle<R>);

impl<R: Runtime> Feedback for WindowFeedback<R> {
    fn report(&mut self, event: Event) {
        let bridge = self.0.state::<Bridge>();
        let mut state = bridge.lock();
        let was_dictating = state.live.is_some();
        state.seq += 1;
        state.remember(&event);
        if let Err(error) = self.0.emit(EVENT, Numbered { seq: state.seq, event }) {
            tracing::warn!(%error, "the window missed an event");
        }
        if state.live.is_some() != was_dictating {
            crate::bar::set_visible(&self.0, !was_dictating);
        }
    }
}
