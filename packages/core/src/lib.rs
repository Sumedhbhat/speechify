pub mod asr;
pub mod audio;
pub mod catalog;
pub mod context;
pub mod diff;
pub mod format;
pub mod http;
pub mod job;
pub mod learn;
pub mod llm;
pub mod native;
pub mod pipeline;
pub mod recording;
pub mod services;
pub mod settings;
pub mod store;
pub mod teacher;
pub mod trace;

pub type Result<T> = std::result::Result<T, String>;

pub(crate) fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(any(test, feature = "fakes"))]
pub mod testing;
