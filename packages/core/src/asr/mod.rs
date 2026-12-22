#[cfg(any(test, feature = "fakes"))]
mod fakes;
mod isolate;
mod phantom;
mod prompt;
mod recognizer;
mod remote;
mod shared;

#[cfg(any(test, feature = "fakes"))]
pub use fakes::Fixed;
pub use isolate::isolate;
pub use phantom::{is_phantom, strip_tags, PHANTOM_BASE_MS, PHANTOM_MS_PER_WORD};
pub use prompt::{prompt, STYLE_PROMPT};
pub use recognizer::{Heard, Hint, Recognizer, Streamed, NOT_STREAMING};
pub use remote::Remote;
pub use shared::Shared;
pub use transcribe_cpp::CancelToken;
