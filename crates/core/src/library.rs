use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use ts_rs::TS;

const SETTINGS: &str = "settings.json";
const HISTORY: &str = "history.jsonl";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    pub cleanup: bool,
    pub bar: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cleanup: true,
            bar: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Entry {
    pub text: String,
    #[ts(type = "number")]
    pub at: u64,
    pub words: u32,
}

#[derive(Clone)]
pub struct Library {
    dir: PathBuf,
    settings: Arc<RwLock<Settings>>,
}

impl Library {
    pub fn open(dir: &Path) -> Result<Library> {
        fs::create_dir_all(dir)?;
        let settings = match fs::read_to_string(dir.join(SETTINGS)) {
            Ok(saved) => serde_json::from_str(&saved).unwrap_or_default(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(error) => return Err(error.into()),
        };
        Ok(Library {
            dir: dir.to_path_buf(),
            settings: Arc::new(RwLock::new(settings)),
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_settings(&self, settings: Settings) -> Result<()> {
        let saved = serde_json::to_string_pretty(&settings)?;
        write_atomically(&self.dir.join(SETTINGS), &saved)?;
        *self.settings.write().unwrap_or_else(PoisonError::into_inner) = settings;
        Ok(())
    }

    pub fn record(&self, text: &str) -> Result<Entry> {
        let entry = Entry {
            text: text.to_string(),
            at: now_millis(),
            words: count_words(text),
        };
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join(HISTORY))?;
        writeln!(file, "{}", serde_json::to_string(&entry)?)?;
        Ok(entry)
    }

    pub fn history(&self, newest: usize) -> Result<Vec<Entry>> {
        let saved = match fs::read_to_string(self.dir.join(HISTORY)) {
            Ok(saved) => saved,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let entries = saved
            .lines()
            .filter_map(|line| serde_json::from_str::<Entry>(line).ok());
        let mut newest_first: Vec<Entry> = entries.collect::<Vec<_>>().into_iter().rev().take(newest).collect();
        newest_first.shrink_to_fit();
        Ok(newest_first)
    }
}

fn write_atomically(path: &Path, contents: &str) -> Result<()> {
    let partial = path.with_extension("partial");
    fs::write(&partial, contents)?;
    fs::rename(partial, path)?;
    Ok(())
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn count_words(text: &str) -> u32 {
    u32::try_from(text.split_whitespace().count()).unwrap_or(u32::MAX)
}
