use crate::app::{Controller, Engines, Platform};
use crate::hotkey::Tracker;
use speechify_core::catalog::{self, Device};
pub use speechify_core::context::Rule;
pub use speechify_core::settings::Settings;
use speechify_core::store::{Clock, Store};
pub use speechify_core::store::{Note, Snippet, Suggestion, Word};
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

    pub fn settings(&self) -> Settings {
        self.store().settings()
    }

    pub fn save_settings(&self, settings: &Settings, launch_at_login: impl FnOnce(bool) -> Result<()>) -> Result<()> {
        Tracker::new(&settings.hotkeys)?;
        launch_at_login(settings.launch_at_login)?;
        self.store().save_settings(settings)
    }

    pub fn dictionary(&self) -> Result<Vec<Word>> {
        self.store().dictionary()
    }

    pub fn add_word(&self, heard: &str, term: &str) -> Result<()> {
        self.store().add_word(heard, term, "manual", self.now()).map(|_| ())
    }

    pub fn remove_word(&self, id: i64) -> Result<()> {
        self.store().remove_word(id)
    }

    pub fn suggestions(&self) -> Result<Vec<Suggestion>> {
        self.store().suggestions()
    }

    pub fn resolve_suggestion(&self, id: i64, accept: bool) -> Result<()> {
        self.store().resolve_suggestion(id, accept, "teacher", self.now())
    }

    pub fn snippets(&self) -> Result<Vec<Snippet>> {
        self.store().snippets()
    }

    pub fn save_snippet(&self, id: Option<i64>, trigger: &str, expansion: &str) -> Result<i64> {
        self.store().save_snippet(id, trigger, expansion)
    }

    pub fn delete_snippet(&self, id: i64) -> Result<()> {
        self.store().delete_snippet(id)
    }

    pub fn notes(&self) -> Result<Vec<Note>> {
        self.store().notes()
    }

    pub fn save_note(&self, id: Option<i64>, title: &str, body: &str) -> Result<i64> {
        self.store().save_note(id, title, body, self.now())
    }

    pub fn delete_note(&self, id: i64) -> Result<()> {
        self.store().delete_note(id)
    }

    pub fn rules(&self) -> Vec<Rule> {
        self.store().rules()
    }

    pub fn save_rules(&self, rules: &[Rule]) -> Result<()> {
        self.store().save_rules(rules)
    }
}

#[cfg(feature = "fakes")]
impl Library {
    pub fn set_data_dir(&mut self, data_dir: PathBuf) {
        self.data_dir = data_dir;
    }
}
