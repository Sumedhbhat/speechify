#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) mod audio;
mod command;
mod compose;
mod dictation;
mod live;
pub mod recognize;
mod request;
mod review;
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) mod text;

pub use compose::{compose, compose_guarded, Destination};
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) use dictation::DICTATION_CLEANER;
pub use dictation::{run, DictationPipeline};
pub use live::{Draft, BLOCK_WORDS};
pub use request::{Outcome, Request};
pub(crate) use review::ReviewPipeline;
pub use text::Composed;
