mod files;
mod history;
mod settings;

use crate::{Result, Word};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

pub use history::Entry;
pub use settings::Settings;

const SETTINGS: &str = "settings.json";
const HISTORY: &str = "history.jsonl";
const VOCABULARY: &str = "vocabulary.json";

#[derive(Clone)]
pub struct Library {
    dir: PathBuf,
    settings: Arc<RwLock<Settings>>,
    vocabulary: Arc<RwLock<Vec<Word>>>,
}

impl Library {
    pub fn open(dir: &Path) -> Result<Library> {
        std::fs::create_dir_all(dir)?;
        Ok(Library {
            dir: dir.to_path_buf(),
            settings: Arc::new(RwLock::new(files::load_or_default(&dir.join(SETTINGS))?)),
            vocabulary: Arc::new(RwLock::new(files::load_or_default(&dir.join(VOCABULARY))?)),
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

    pub fn vocabulary(&self) -> Vec<Word> {
        self.vocabulary.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_vocabulary(&self, words: Vec<Word>) -> Result<()> {
        let mut current = self.vocabulary.write().unwrap_or_else(PoisonError::into_inner);
        files::save(&self.dir.join(VOCABULARY), &words)?;
        *current = words;
        Ok(())
    }

    pub fn record(&self, text: &str) -> Result<Entry> {
        history::append(&self.dir.join(HISTORY), text)
    }

    pub fn history(&self, newest: usize) -> Result<Vec<Entry>> {
        history::newest(&self.dir.join(HISTORY), newest)
    }
}
