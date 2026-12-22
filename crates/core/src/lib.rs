mod cleanup;
mod dictate;
mod event;
mod listen;
mod models;
mod platform;
mod recognizer;
mod start;
mod transcript;

pub use cleanup::{TextPipeline, TextStage};
pub use dictate::run;
pub use event::Event;
pub use models::ModelFile;
pub use platform::{Feedback, KeyEvent, Listener, Microphone, Platform};
pub use recognizer::{Dictation, Recognizer};
pub use start::start;
pub use transcript::Transcript;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub const SAMPLE_RATE: u32 = 16_000;
