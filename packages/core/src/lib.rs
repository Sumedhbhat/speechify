mod dictate;
mod platform;
mod recognizer;

pub use dictate::{dictate, run};
pub use platform::{Event, Platform, Recording};
pub use recognizer::{Dictation, Recognizer};
pub use transcribe_cpp::StreamText;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const SAMPLE_RATE: u32 = 16_000;
