#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) mod audio;
mod command;
mod compose;
mod live;
pub mod recognize;
mod request;
mod run;
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) mod text;

pub use compose::{compose, compose_guarded, Destination};
pub use live::{Draft, BLOCK_WORDS};
pub use request::{Outcome, Request};
pub use run::{run, Pipeline};
pub use text::Composed;
