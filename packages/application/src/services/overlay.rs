use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Bar {
    Idle,
    Listening { command: bool, locked: bool },
    Processing,
    Done { words: u32 },
    Card { text: String, message: String },
    Notice { message: String, error: bool, undo: bool },
}

pub trait Overlay {
    fn show(&mut self, bar: Bar);
}
