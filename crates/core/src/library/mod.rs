mod files;
mod history;

use crate::text::{Term, resolve};
use crate::{Key, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use ts_rs::TS;

pub use history::Entry;

const SETTINGS: &str = "settings.json";
const HISTORY: &str = "history.jsonl";
const VOCABULARY: &str = "vocabulary.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    pub cleanup: bool,
    pub bar: bool,
    pub key: Key,
    pub hands_free: bool,
    pub polish: bool,
    pub model_url: String,
    pub model_name: String,
}

pub const LOCAL_MODEL_URL: &str = "http://127.0.0.1:11434";
pub const LOCAL_MODEL_NAME: &str = "gemma3:4b";

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cleanup: true,
            bar: true,
            key: Key::RightShift,
            hands_free: false,
            polish: false,
            model_url: LOCAL_MODEL_URL.to_string(),
            model_name: LOCAL_MODEL_NAME.to_string(),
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

    pub fn record(&self, text: &str) -> Result<Entry> {
        history::append(&self.dir.join(HISTORY), text)
    }

    pub fn history(&self, newest: usize) -> Result<Vec<Entry>> {
        history::newest(&self.dir.join(HISTORY), newest)
    }
}
