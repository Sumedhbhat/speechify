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

    pub fn remove_superseded_models(&self) -> Vec<String> {
        let dir = self.models_dir();
        let kept: Vec<String> = catalog::models()
            .iter()
            .map(|model| catalog::path(&dir, model))
            .flat_map(|path| [path.with_extension("part"), path])
            .filter_map(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()))
            .collect();
        let Ok(entries) = std::fs::read_dir(&dir) else { return vec![] };
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase());
                path.is_file()
                    && name.is_some_and(|name| {
                        !kept.contains(&name) && (name.ends_with(".gguf") || name.ends_with(".part"))
                    })
            })
            .filter(|path| std::fs::remove_file(path).is_ok())
            .filter_map(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
            .collect()
    }
}
