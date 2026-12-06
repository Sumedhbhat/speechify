use crate::library::Library;
use speechify_core::teacher;
use speechify_core::Result;
use std::path::PathBuf;

impl Library {
    pub fn export_training(&self) -> Result<PathBuf> {
        let lines = teacher::export(&self.store().all()?);
        if lines.is_empty() {
            return Err("Nothing to export yet. Dictations appear here after a nightly review.".into());
        }
        let path = self.data_dir().join("training.jsonl");
        std::fs::write(&path, lines).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        Ok(path)
    }
}
