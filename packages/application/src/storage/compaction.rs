use crate::library::Library;
use serde::Serialize;
use speechify_core::recording::{Pcm, EXTENSION};
use speechify_core::Result;
use std::io::Write;
use std::path::Path;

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

impl Library {
    pub fn compact_recordings(&self, keep_going: &dyn Fn() -> bool) -> Compaction {
        let mut compaction = Compaction::default();
        let suffix = format!(".{EXTENSION}");
        let waiting = self.store().recordings().unwrap_or_default();
        for (id, name) in waiting.into_iter().filter(|(_, name)| !name.ends_with(&suffix)) {
            if !keep_going() {
                break;
            }
            match self.compact(id, &name) {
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
        let source = dir.join(name);
        let original = std::fs::read(&source).map_err(|e| format!("Could not read {name}: {e}"))?;
        let pcm = Pcm::read(&original)?;
        let compressed = pcm.flac()?;
        let renamed = Path::new(name).with_extension(EXTENSION).to_string_lossy().into_owned();
        let target = dir.join(&renamed);
        let partial = target.with_extension("part");
        let unwritten = |e: std::io::Error| format!("Could not write {renamed}: {e}");
        write_synced(&partial, &compressed).map_err(unwritten)?;
        let written = std::fs::read(&partial).map_err(unwritten)?;
        if Pcm::read(&written).ok().as_ref() != Some(&pcm) {
            let _ = std::fs::remove_file(&partial);
            return Err(format!("{renamed} did not decode to the original audio"));
        }
        std::fs::rename(&partial, &target).map_err(unwritten)?;
        if !self.store().rename_recording(id, name, &renamed)? {
            let _ = std::fs::remove_file(&target);
            return Err(format!("{name} changed while it was being compressed"));
        }
        let _ = std::fs::remove_file(&source);
        Ok((original.len() as u64).saturating_sub(written.len() as u64))
    }
}
