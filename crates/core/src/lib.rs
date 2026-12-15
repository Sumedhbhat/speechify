mod dictate;
mod platform;
mod recognizer;
mod transcript;

pub use dictate::{dictate, run};
pub use platform::{Event, Feedback, Platform, Recording};
pub use recognizer::{Dictation, Recognizer};
pub use transcript::Transcript;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub const SAMPLE_RATE: u32 = 16_000;
