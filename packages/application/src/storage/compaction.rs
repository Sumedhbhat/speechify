use crate::library::Library;
use serde::Serialize;
use speechify_core::recording::{Pcm, EXTENSION};
use speechify_core::Result;
use std::io::Write;
use std::path::Path;

const WAV: &str = "wav";
const PART: &str = "part";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Compaction {
    pub converted: usize,
    pub failed: usize,
    pub saved_bytes: u64,
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn publish(pcm: &Pcm, partial: &Path, target: &Path) -> Result<()> {
    let unwritten = |e: std::io::Error| format!("Could not write {}: {e}", target.display());
    write_synced(partial, &pcm.flac()?).map_err(unwritten)?;
    if Pcm::read(&std::fs::read(partial).map_err(unwritten)?).ok().as_ref() != Some(pcm) {
        return Err(format!("{} did not decode to the original audio", target.display()));
    }
    std::fs::rename(partial, target).map_err(unwritten)
}

impl Library {
    pub fn compact_recordings(&self, keep_going: &dyn Fn() -> bool) -> Compaction {
        let mut compaction = Compaction::default();
        let suffix = format!(".{EXTENSION}");
        let dir = self.audio_dir();
        let waiting = self.store().recordings().unwrap_or_default();
        for (id, name) in waiting {
            let compressed = name.ends_with(&suffix);
            if compressed && !dir.join(&name).with_extension(WAV).exists() {
                continue;
            }
            if !keep_going() {
                break;
            }
            let result = if compressed { self.remove_original(&name) } else { self.compact(id, &name) };
            match result {
                Ok(saved_bytes) => {
                    compaction.converted += 1;
                    compaction.saved_bytes += saved_bytes;
                }
                Err(_) => compaction.failed += 1,
            }
        }
        let _ = self.store().checkpoint();
        compaction
    }

    fn compact(&self, id: i64, name: &str) -> Result<u64> {
        let dir = self.audio_dir();
        let original = std::fs::read(dir.join(name)).map_err(|e| format!("Could not read {name}: {e}"))?;
        let pcm = Pcm::read(&original)?;
        let renamed = Path::new(name).with_extension(EXTENSION).to_string_lossy().into_owned();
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
