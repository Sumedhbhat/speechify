use super::recordings::file;
use crate::library::Library;
use serde::Serialize;
use speechify_core::recording::{Pcm, EXTENSION};
use speechify_core::Result;
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

const WAV: &str = "wav";
const PART: &str = "part";
const CHECKPOINT_ATTEMPTS: usize = 200;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Compaction {
    pub converted: usize,
    pub failed: usize,
    pub saved_bytes: u64,
}

enum Step {
    Compress,
    Repoint,
}

fn sibling(name: &str, extension: &str) -> String {
    Path::new(name).with_extension(extension).to_string_lossy().into_owned()
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(unix)]
fn sync_folder(dir: &Path) -> std::io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_folder(_: &Path) -> std::io::Result<()> {
    Ok(())
}

fn publish(pcm: &Pcm, partial: &Path, target: &Path) -> Result<()> {
    let unwritten = |e: std::io::Error| format!("Could not write {}: {e}", target.display());
    write_synced(partial, &pcm.flac()?).map_err(unwritten)?;
    if Pcm::read(&std::fs::read(partial).map_err(unwritten)?).ok().as_ref() != Some(pcm) {
        return Err(format!("{} did not decode to the original audio", target.display()));
    }
    std::fs::rename(partial, target).map_err(unwritten)?;
    sync_folder(target.parent().unwrap_or(Path::new("."))).map_err(unwritten)
}

impl Library {
    pub fn compact_recordings(&self, keep_going: &dyn Fn() -> bool) -> Compaction {
        let mut compaction = Compaction::default();
        let Ok(rows) = self.store().recordings() else { return compaction };
        let named: HashSet<&str> = rows.iter().map(|(_, name)| name.as_str()).collect();
        self.sweep(&named);
        for (id, name) in &rows {
            let step = match self.step(name, &named) {
                Ok(Some(step)) => step,
                Ok(None) => continue,
                Err(_) => {
                    compaction.failed += 1;
                    continue;
                }
            };
            if !keep_going() {
                break;
            }
            let result = match step {
                Step::Compress => self.compact(*id, name),
                Step::Repoint => self.repoint(*id, name),
            };
            match result {
                Ok(saved_bytes) => {
                    compaction.converted += 1;
                    compaction.saved_bytes += saved_bytes;
                }
                Err(_) => compaction.failed += 1,
            }
        }
        compaction
    }

    pub fn checkpoint(&self, keep_going: &dyn Fn() -> bool) -> bool {
        for _ in 0..CHECKPOINT_ATTEMPTS {
            if self.store().checkpoint().is_ok() {
                return true;
            }
            if !keep_going() {
                break;
            }
        }
        false
    }

    fn sweep(&self, named: &HashSet<&str>) {
        let Ok(entries) = std::fs::read_dir(self.audio_dir()) else { return };
        for path in entries.flatten().map(|entry| entry.path()) {
            let leftover = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(WAV) || extension.eq_ignore_ascii_case(PART));
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
            if leftover && path.is_file() && name.is_some_and(|name| !named.contains(name.as_str())) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    fn step(&self, name: &str, named: &HashSet<&str>) -> Result<Option<Step>> {
        let dir = self.audio_dir();
        let path = file(&dir, name)?;
        let compressed = sibling(name, EXTENSION);
        if name == compressed {
            return Ok(None);
        }
        if named.contains(compressed.as_str()) {
            return Err(format!("{compressed} belongs to another dictation"));
        }
        if !path.exists() && dir.join(&compressed).is_file() {
            return Ok(Some(Step::Repoint));
        }
        Ok(Some(Step::Compress))
    }

    fn compact(&self, id: i64, name: &str) -> Result<u64> {
        let dir = self.audio_dir();
        let original = std::fs::read(dir.join(name)).map_err(|e| format!("Could not read {name}: {e}"))?;
        let pcm = Pcm::read(&original)?;
        let renamed = sibling(name, EXTENSION);
        let target = dir.join(&renamed);
        let partial = target.with_extension(PART);
        if let Err(error) = publish(&pcm, &partial, &target) {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
        match self.store().rename_recording(id, name, &renamed) {
            Ok(true) => self.remove_original(&renamed),
            Ok(false) => {
                let _ = std::fs::remove_file(&target);
                Err(format!("{name} changed while it was being compressed"))
            }
            Err(error) => {
                let _ = std::fs::remove_file(&target);
                Err(error)
            }
        }
    }

    fn repoint(&self, id: i64, name: &str) -> Result<u64> {
        let renamed = sibling(name, EXTENSION);
        let compressed =
            std::fs::read(self.audio_dir().join(&renamed)).map_err(|e| format!("Could not read {renamed}: {e}"))?;
        Pcm::read(&compressed)?;
        match self.store().rename_recording(id, name, &renamed)? {
            true => Ok(0),
            false => Err(format!("{name} changed while it was being repaired")),
        }
    }

    fn remove_original(&self, renamed: &str) -> Result<u64> {
        let target = self.audio_dir().join(renamed);
        let source = target.with_extension(WAV);
        let unreadable = |e: std::io::Error| format!("Could not read {renamed}: {e}");
        let original = std::fs::read(&source).map_err(unreadable)?;
        let compressed = std::fs::read(&target).map_err(unreadable)?;
        if Pcm::read(&compressed)? != Pcm::read(&original)? {
            return Err(format!("{renamed} does not hold the same audio as its WAV"));
        }
        std::fs::remove_file(&source).map_err(|e| format!("Could not remove the WAV of {renamed}: {e}"))?;
        Ok((original.len() as u64).saturating_sub(compressed.len() as u64))
    }
}
