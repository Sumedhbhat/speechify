use super::progress::{Progress, Throttle};
use speechify_core::catalog::{self, Model};
use speechify_core::Result;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default, Clone)]
pub struct Downloads(Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>);

impl Downloads {
    pub(super) fn active(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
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
