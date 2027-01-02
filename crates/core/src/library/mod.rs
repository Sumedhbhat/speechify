mod files;
mod history;
mod learned;
mod recordings;
mod unfinished;

use crate::text::{Term, resolve};
use crate::{Key, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use ts_rs::TS;

pub use history::{Entry, Kept};
pub(crate) use unfinished::{Recording, Take};

const SETTINGS: &str = "settings.json";
const HISTORY: &str = "history.jsonl";
const VOCABULARY: &str = "vocabulary.json";
const RECORDINGS: &str = "recordings";
const LEARNED: &str = "learned";
const UNFINISHED: &str = "unfinished";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    pub cleanup: bool,
    pub bar: bool,
    pub key: Key,
    pub hands_free: bool,
    pub polish: bool,
    pub polish_url: String,
    pub polish_model: String,
    pub keep_recordings: bool,
    pub learned_words: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub channel: Option<Channel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Channel {
    Stable,
    Nightly,
    Preview,
}

pub const OLLAMA_URL: &str = "http://127.0.0.1:11434";
pub const OLLAMA_MODEL: &str = "gemma3:4b";

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cleanup: true,
            bar: true,
            key: Key::RightShift,
            hands_free: false,
            polish: false,
            polish_url: OLLAMA_URL.to_string(),
            polish_model: OLLAMA_MODEL.to_string(),
            keep_recordings: true,
            learned_words: false,
            channel: None,
        }
    }
}

#[derive(Clone)]
pub struct Library {
    dir: PathBuf,
    settings: Arc<RwLock<Settings>>,
    vocabulary: Arc<RwLock<Vec<Term>>>,
}

impl Library {
    pub fn open(dir: &Path) -> Result<Library> {
        std::fs::create_dir_all(dir)?;
        Ok(Library {
            dir: dir.to_path_buf(),
            settings: Arc::new(RwLock::new(files::load_or_default(&dir.join(SETTINGS))?)),
            vocabulary: Arc::new(RwLock::new(resolve(&files::load_or_default::<Vec<Term>>(
                &dir.join(VOCABULARY),
            )?))),
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_settings(&self, settings: Settings) -> Result<()> {
        let mut current = self.settings.write().unwrap_or_else(PoisonError::into_inner);
        files::save(&self.dir.join(SETTINGS), &settings)?;
        *current = settings;
        Ok(())
    }

    pub fn vocabulary(&self) -> Vec<Term> {
        self.vocabulary.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_vocabulary(&self, terms: &[Term]) -> Result<Vec<Term>> {
        let terms = resolve(terms);
        let mut current = self.vocabulary.write().unwrap_or_else(PoisonError::into_inner);
        files::save(&self.dir.join(VOCABULARY), &terms)?;
        current.clone_from(&terms);
        Ok(terms)
    }

    pub fn words(&self, settings: &Settings) -> Vec<Term> {
        let yours = self.vocabulary();
        if !settings.learned_words {
            return yours;
        }
        let mut words = learned::merged(&self.dir.join(LEARNED));
        words.extend(yours);
        resolve(&words)
    }

    pub fn record(&self, kept: &Kept<'_>, with_recording: bool) -> Result<Entry> {
        self.append(kept, with_recording, None)
    }

    pub(crate) fn record_from(&self, kept: &Kept<'_>, with_recording: bool, recording: &Take) -> Result<Entry> {
        self.append(kept, with_recording, Some(&recording.id))
    }

    fn append(&self, kept: &Kept<'_>, with_recording: bool, recording: Option<&str>) -> Result<Entry> {
        let at = history::now();
        let audio = with_recording.then(|| recordings::file_name(at));
        history::append(&self.dir.join(HISTORY), at, kept, audio.as_deref(), recording)
    }

    pub fn keep_recording(&self, entry: &Entry, audio: &[f32]) -> Result<()> {
        recordings::save(&self.dir.join(RECORDINGS), entry.at, audio)
    }

    pub(crate) fn has_recorded(&self, recording: &Take) -> Result<bool> {
        history::has_recording(&self.dir.join(HISTORY), &recording.id)
    }

    pub fn history(&self, newest: usize) -> Result<Vec<Entry>> {
        history::newest(&self.dir.join(HISTORY), newest)
    }

    pub(crate) fn start_recording(&self) -> Result<Recording> {
        Recording::start(&self.dir.join(UNFINISHED))
    }

    pub(crate) fn unfinished(&self) -> Vec<Take> {
        unfinished::left_over(&self.dir.join(UNFINISHED))
    }
}
