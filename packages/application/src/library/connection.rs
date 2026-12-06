use crate::dictation::Controller;
use crate::services::{Engines, Platform};
use speechify_core::catalog::{self, Device};
use speechify_core::store::{Clock, Store};
use speechify_core::Result;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const DATABASE: &str = "speechify.db";

pub struct Library {
    store: Mutex<Store>,
    data_dir: PathBuf,
    clock: fn() -> Clock,
}

impl Library {
    pub fn open(data_dir: &Path, clock: fn() -> Clock) -> Result<Library> {
        std::fs::create_dir_all(data_dir).map_err(|e| format!("Could not create {}: {e}", data_dir.display()))?;
        Ok(Library {
            store: Mutex::new(Store::open(&data_dir.join(DATABASE))?),
            data_dir: data_dir.to_path_buf(),
            clock,
        })
    }

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    pub(crate) fn connect(&self) -> Result<Store> {
        Store::open(&self.database())
    }

    pub fn database(&self) -> PathBuf {
        self.data_dir.join(DATABASE)
    }

    pub fn controller<P: Platform, E: Engines>(
        &self,
        platform: P,
        engines: E,
        devices: impl FnOnce() -> Vec<Device>,
    ) -> Result<Controller<P, E>> {
        let store = self.connect()?;
        if store.get("settings").is_none() {
            if let Ok(Some(plan)) = catalog::first_run(&store, &devices()) {
                let _ = store.set("first_run_plan", &plan.reason);
            }
        }
        Ok(Controller::new(platform, engines, store))
    }

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    pub(crate) fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    pub(crate) fn now(&self) -> Clock {
        (self.clock)()
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn models_dir(&self) -> PathBuf {
        self.data_dir.join("models")
    }

    pub fn audio_dir(&self) -> PathBuf {
        self.data_dir.join("audio")
    }
}

#[cfg(feature = "fakes")]
impl Library {
    pub fn set_data_dir(&mut self, data_dir: PathBuf) {
        self.data_dir = data_dir;
    }
}
