use crate::library::Library;
use serde::Serialize;
use speechify_core::catalog::{self, Model};
use speechify_core::llm::Chat;
use speechify_core::settings::Settings;
use speechify_core::Result;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Serialize)]
pub struct SpeechModel {
    id: String,
    name: String,
    bytes: u64,
    notes: String,
    wants_gpu: bool,
    /// Made for the streaming setup.
    streaming: bool,
    installed: bool,
    active: bool,
    teacher: bool,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Progress {
    id: String,
    done: u64,
    total: u64,
    finished: bool,
    error: String,
}

const REPORT_EVERY: Duration = Duration::from_millis(200);

struct Throttle(Option<Instant>);

impl Throttle {
    fn due(&mut self) -> bool {
        let due = self.0.is_none_or(|last| last.elapsed() > REPORT_EVERY);
        if due {
            self.0 = Some(Instant::now());
        }
        due
    }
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

#[derive(Default, Clone)]
pub struct Downloads(Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>);

impl Downloads {
    fn active(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn begin(&self, id: &str) -> Result<Option<Download>> {
        let model = catalog::find(id)?;
        let cancel = Arc::new(AtomicBool::new(false));
        match self.active().entry(model.id.clone()) {
            Entry::Occupied(_) => return Ok(None),
            Entry::Vacant(entry) => {
                entry.insert(cancel.clone());
            }
        }
        Ok(Some(Download {
            model,
            cancel,
            downloads: self.clone(),
        }))
    }

    pub fn cancel(&self, id: &str) {
        if let Some(cancel) = self.active().get(id) {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

pub struct Download {
    model: Model,
    cancel: Arc<AtomicBool>,
    downloads: Downloads,
}

impl Download {
    pub fn run(self, dir: &Path, report: impl FnMut(Progress)) {
        let model = self.model.clone();
        self.run_with(|progress| catalog::download(dir, &model, progress), report);
    }

    fn run_with(
        self,
        fetch: impl FnOnce(&mut dyn FnMut(u64, u64) -> bool) -> Result<PathBuf>,
        mut report: impl FnMut(Progress),
    ) {
        let id = self.model.id.clone();
        let mut throttle = Throttle(None);
        let result = fetch(&mut |done, total| {
            // A few updates a second is plenty for a progress bar.
            if throttle.due() {
                report(Progress {
                    id: id.clone(),
                    done,
                    total,
                    finished: false,
                    error: String::new(),
                });
            }
            !self.cancel.load(Ordering::Relaxed)
        });
        self.downloads.active().remove(&id);
        report(Progress {
            id,
            done: self.model.bytes,
            total: self.model.bytes,
            finished: true,
            error: result.err().unwrap_or_default(),
        });
    }
}

/// Whether the language-model server answers, and the models it has.
#[derive(Debug, Serialize)]
pub struct RewriteStatus {
    pub reachable: bool,
    pub models: Vec<String>,
}

fn chat(settings: &Settings, model: &str, seconds: u64) -> Chat {
    Chat::new(
        &settings.rewrite.url,
        &settings.rewrite.key,
        model,
        Duration::from_secs(seconds),
    )
}

pub fn rewrite_status(settings: &Settings) -> RewriteStatus {
    let models = chat(settings, &settings.rewrite.model, 2).models();
    RewriteStatus {
        reachable: models.is_ok(),
        models: models.unwrap_or_default(),
    }
}

pub struct Pull {
    chat: Chat,
    model: String,
}

pub fn pull_rewrite_model(settings: &Settings, model: &str) -> Result<Pull> {
    let chat = chat(settings, model, 10);
    // Fail now, with a clear message, if the server is not there.
    chat.models()?;
    Ok(Pull {
        chat,
        model: model.into(),
    })
}

impl Pull {
    pub fn run(self, mut report: impl FnMut(Progress)) {
        let mut throttle = Throttle(None);
        let result = self.chat.pull(&mut |done, total| {
            if throttle.due() {
                report(Progress {
                    id: self.model.clone(),
                    done,
                    total,
                    finished: false,
                    error: String::new(),
                });
            }
        });
        report(Progress {
            id: self.model,
            done: 0,
            total: 0,
            finished: true,
            error: result.err().unwrap_or_default(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::library;
    use speechify_core::testing::{Reply, Server};

    fn progress(id: &str, done: u64, total: u64, finished: bool, error: &str) -> Progress {
        Progress {
            id: id.into(),
            done,
            total,
            finished,
            error: error.into(),
        }
    }

    #[test]
    fn lists_the_catalog_with_what_is_installed() {
        let library = library("models-list");
        let dictation = catalog::dictation();
        std::fs::create_dir_all(library.models_dir()).unwrap();
        std::fs::File::create(catalog::path(&library.models_dir(), &dictation))
            .unwrap()
            .set_len(dictation.bytes)
            .unwrap();
        let models = library.speech_models();
        let active = models.iter().find(|model| model.active).unwrap();
        assert_eq!(
            (active.id.as_str(), active.installed, active.teacher),
            (dictation.id.as_str(), true, false)
        );
        let teacher = models.iter().find(|model| model.teacher).unwrap();
        assert!(!teacher.installed && !teacher.active);
        let json = serde_json::to_value(&models[0]).unwrap();
        for field in [
            "id",
            "name",
            "bytes",
            "notes",
            "wants_gpu",
            "streaming",
            "installed",
            "active",
            "teacher",
        ] {
            assert!(json.get(field).is_some(), "{field}");
        }
    }

    #[test]
    fn one_download_per_model_reporting_progress_until_it_finishes() {
        let downloads = Downloads::default();
        assert!(downloads.begin("nope").is_err());
        let id = catalog::dictation().id;
        let download = downloads.begin(&id).unwrap().unwrap();
        assert!(downloads.begin(&id).unwrap().is_none(), "already running");

        let library = library("models-download");
        assert!(library
            .delete_model(&downloads, &id)
            .unwrap_err()
            .starts_with("Cancel this download"));

        let mut seen = Vec::new();
        let mut answers = Vec::new();
        download.run_with(
            |progress| {
                answers.push(progress(1, 10));
                answers.push(progress(2, 10));
                downloads.cancel(&id);
                answers.push(progress(3, 10));
                Err("stopped".into())
            },
            |update| seen.push(update),
        );
        assert_eq!(answers, [true, true, false], "the cancel flag stops the fetch");
        let bytes = catalog::dictation().bytes;
        assert_eq!(
            seen,
            [
                progress(&id, 1, 10, false, ""),
                progress(&id, bytes, bytes, true, "stopped")
            ],
            "updates within a fraction of a second are skipped"
        );
        assert!(
            downloads.begin(&id).unwrap().is_some(),
            "a finished download can start again"
        );
        downloads.cancel("not running");
    }

    #[test]
    fn a_download_already_on_disk_finishes_without_fetching() {
        let library = library("models-present");
        let model = catalog::teacher();
        std::fs::create_dir_all(library.models_dir()).unwrap();
        std::fs::File::create(catalog::path(&library.models_dir(), &model))
            .unwrap()
            .set_len(model.bytes)
            .unwrap();
        let mut seen = Vec::new();
        Downloads::default()
            .begin(&model.id)
            .unwrap()
            .unwrap()
            .run(&library.models_dir(), |update| seen.push(update));
        assert_eq!(seen, [progress(&model.id, model.bytes, model.bytes, true, "")]);
    }

    #[test]
    fn deletes_a_model_and_its_partial_download() {
        let library = library("models-delete");
        let downloads = Downloads::default();
        let model = catalog::teacher();
        let path = catalog::path(&library.models_dir(), &model);
        assert!(library.delete_model(&downloads, "nope").is_err());
        library.delete_model(&downloads, &model.id).unwrap();

        std::fs::create_dir_all(library.models_dir()).unwrap();
        std::fs::write(&path, b"model").unwrap();
        std::fs::write(path.with_extension("part"), b"part").unwrap();
        library.delete_model(&downloads, &model.id).unwrap();
        assert!(!path.exists() && !path.with_extension("part").exists());

        std::fs::create_dir_all(path.join("busy")).unwrap();
        let error = library.delete_model(&downloads, &model.id).unwrap_err();
        assert!(error.starts_with("Could not delete Whisper large-v3"), "{error}");
    }

    #[test]
    fn asks_the_server_for_its_models_and_pulls_one() {
        let mut settings = Settings::default();
        settings.rewrite.url = "http://127.0.0.1:9".into();
        let status = rewrite_status(&settings);
        assert!(!status.reachable && status.models.is_empty());
        assert!(pull_rewrite_model(&settings, "qwen3:1.7b").is_err());

        let tags = r#"{"models":[{"name":"qwen3:1.7b"}]}"#;
        let lines = "{\"completed\":1,\"total\":4}\n{\"completed\":2,\"total\":4}\n{\"status\":\"success\"}\n";
        let server = Server::start(vec![Reply::json(tags), Reply::json(tags), Reply::json(lines)]);
        settings.rewrite.url = server.base();
        let status = rewrite_status(&settings);
        assert!(status.reachable);
        assert_eq!(status.models, ["qwen3:1.7b"]);

        let mut seen = Vec::new();
        pull_rewrite_model(&settings, "gemma3:4b")
            .unwrap()
            .run(|update| seen.push(update));
        assert_eq!(
            seen,
            [
                progress("gemma3:4b", 1, 4, false, ""),
                progress("gemma3:4b", 0, 0, true, "")
            ]
        );
        assert!(String::from_utf8_lossy(&server.requests()[2].body).contains("gemma3:4b"));
    }
}
