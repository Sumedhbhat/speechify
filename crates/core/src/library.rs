use crate::{Key, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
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
    pub key: Key,
    pub hands_free: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cleanup: true,
            bar: true,
            key: Key::RightShift,
            hands_free: false,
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
        let settings = load_settings(&dir.join(SETTINGS))?;
        Ok(Library {
            dir: dir.to_path_buf(),
            settings: Arc::new(RwLock::new(settings)),
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_settings(&self, settings: Settings) -> Result<()> {
        let mut current = self.settings.write().unwrap_or_else(PoisonError::into_inner);
        write_atomically(&self.dir.join(SETTINGS), &serde_json::to_string_pretty(&settings)?)?;
        *current = settings;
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
            .read(true)
            .append(true)
            .open(self.dir.join(HISTORY))?;
        if !ends_with_newline(&mut file)? {
            file.write_all(b"\n")?;
        }
        writeln!(file, "{}", serde_json::to_string(&entry)?)?;
        Ok(entry)
    }

    pub fn history(&self, newest: usize) -> Result<Vec<Entry>> {
        let saved = match fs::read(self.dir.join(HISTORY)) {
            Ok(saved) => saved,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let lines = saved.rsplit(|byte| *byte == b'\n');
        Ok(lines
            .filter_map(|line| serde_json::from_slice::<Entry>(line).ok())
            .take(newest)
            .collect())
    }
}

fn load_settings(path: &Path) -> Result<Settings> {
    let saved = match fs::read_to_string(path) {
        Ok(saved) => saved,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(error) => return Err(error.into()),
    };
    match serde_json::from_str(&saved) {
        Ok(settings) => Ok(settings),
        Err(error) => {
            let kept = fs::rename(path, path.with_extension("damaged.json"));
            let note = if kept.is_ok() { "kept it as settings.damaged.json" } else { "could not keep a copy" };
            eprintln!("speechify: settings.json could not be read ({error}); {note}; using the defaults");
            Ok(Settings::default())
        }
    }
}

fn ends_with_newline(file: &mut fs::File) -> Result<bool> {
    if file.metadata()?.len() == 0 {
        return Ok(true);
    }
    let mut last = [0u8];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    Ok(last[0] == b'\n')
}

fn write_atomically(path: &Path, contents: &str) -> Result<()> {
    let partial = path.with_extension("partial");
    let mut file = fs::File::create(&partial)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()?;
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
