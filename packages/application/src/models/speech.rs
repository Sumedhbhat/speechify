use super::Downloads;
use crate::library::Library;
use serde::Serialize;
use speechify_core::catalog;
use speechify_core::Result;

#[derive(Debug, Serialize)]
pub struct SpeechModel {
    id: String,
    name: String,
    bytes: u64,
    notes: String,
    wants_gpu: bool,
    streaming: bool,
    installed: bool,
    active: bool,
    teacher: bool,
}

impl Library {
    pub fn speech_models(&self) -> Vec<SpeechModel> {
        let dir = self.models_dir();
        let (dictation, teacher) = (catalog::dictation().id, catalog::teacher().id);
        catalog::models()
            .into_iter()
            .map(|model| SpeechModel {
                installed: catalog::installed(&dir, &model),
                active: model.id == dictation,
                teacher: model.id == teacher,
                id: model.id,
                name: model.name,
                bytes: model.bytes,
                notes: model.notes,
                wants_gpu: model.wants_gpu,
                streaming: model.streaming,
            })
            .collect()
    }

    pub fn delete_model(&self, downloads: &Downloads, id: &str) -> Result<()> {
        let model = catalog::find(id)?;
        let path = catalog::path(&self.models_dir(), &model);
        if downloads.active().contains_key(id) {
            return Err("Cancel this download and wait for it to finish before deleting the model.".into());
        }
        let _ = std::fs::remove_file(path.with_extension("part"));
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| {
                format!(
                    "Could not delete {}: {e}. Is it in use? Switch models first.",
                    model.name
                )
            })?;
        }
        Ok(())
    }
}

#[cfg(feature = "fakes")]
impl SpeechModel {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn installed(&self) -> bool {
        self.installed
    }
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn teacher(&self) -> bool {
        self.teacher
    }
}
