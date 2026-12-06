use crate::worker::Shared;
use std::sync::Arc;
use tauri::State;

pub mod bar;
pub mod diagnostics;
pub mod history;
pub mod insights;
pub mod models;
pub mod notes;
pub mod preview;
pub mod review;
pub mod rules;
pub mod settings;
pub mod status;
pub mod updates;
pub mod vocabulary;

type App<'a> = State<'a, Arc<Shared>>;
