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

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    fn run_with(
        self,
        fetch: impl FnOnce(&mut dyn FnMut(u64, u64) -> bool) -> Result<PathBuf>,
        mut report: impl FnMut(Progress),
    ) {
        let id = self.model.id.clone();
        let mut throttle = Throttle(None);
        let result = fetch(&mut |done, total| {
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

#[cfg(feature = "fakes")]
impl Progress {
    pub fn new(id: &str, done: u64, total: u64, finished: bool, error: &str) -> Progress {
        Progress {
            id: id.into(),
            done,
            total,
            finished,
            error: error.into(),
        }
    }
}
