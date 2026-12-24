mod dictate;
mod event;
mod insight;
mod language_model;
mod library;
mod listen;
mod models;
mod platform;
mod recognizer;
mod remembering;
mod shortcut;
mod start;
mod text;
mod transcript;
mod transcription;

pub use dictate::run;
pub use event::Event;
pub use insight::{Timing, Timings};
pub use language_model::Chat;
pub use library::{Entry, Library, Settings};
pub use models::ModelFile;
pub use platform::{Feedback, KeyEvent, Listener, Microphone, Platform};
pub use recognizer::{Dictation, Recognizer};
pub use remembering::Remembering;
pub use shortcut::Key;
pub use start::start;
pub use text::{Cleaned, Rewriter, Term, TextPipeline, TextStage};
pub use transcript::Transcript;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub const SAMPLE_RATE: u32 = 16_000;
