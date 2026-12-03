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
        // First start: pick the models this machine runs fast.
        if store.get("settings").is_none() {
            if let Ok(Some(plan)) = catalog::first_run(&store, &devices()) {
                let _ = store.set("first_run_plan", &plan.reason);
            }
        }
        Ok(Controller::new(platform, engines, store))
    }

    pub(crate) fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use speechify_core::context::Category;

    pub fn clock() -> Clock {
        Clock {
            now: 1_800_000_000,
            offset_min: 330,
        }
    }

    pub fn library(name: &str) -> Library {
        Library::open(&speechify_core::testing::temp_dir(name), clock).unwrap()
    }

    pub fn with_missing_data_dir(mut library: Library) -> Library {
        library.data_dir = library.data_dir.join("missing");
        library
    }

    #[test]
    fn opens_its_folders_and_a_second_connection() {
        let dir = speechify_core::testing::temp_dir("library-open").join("nested");
        let library = Library::open(&dir, clock).unwrap();
        assert!(dir.join("speechify.db").exists());
        assert_eq!(library.database(), dir.join("speechify.db"));
        assert_eq!(library.data_dir(), dir);
        assert_eq!(library.models_dir(), dir.join("models"));
        assert_eq!(library.audio_dir(), dir.join("audio"));
        library.save_note(None, "Plan", "Ship it").unwrap();
        assert_eq!(library.connect().unwrap().notes().unwrap()[0].title, "Plan");

        let file = speechify_core::testing::temp_dir("library-file").join("taken");
        std::fs::write(&file, "").unwrap();
        assert!(Library::open(&file, clock)
            .err()
            .unwrap()
            .starts_with("Could not create"));
    }

    #[test]
    fn settings_are_checked_then_applied_then_stored() {
        let library = library("library-settings");
        let mut settings = library.settings();
        settings.launch_at_login = false;
        settings.sounds = false;

        let mut bad = settings.clone();
        bad.hotkeys.push_to_talk = "Nonsense+Key".into();
        let asked = std::cell::Cell::new(None);
        let record = |on| {
            asked.set(Some(on));
            Ok(())
        };
        assert!(library.save_settings(&bad, record).is_err());
        assert_eq!(
            asked.get(),
            None,
            "an unusable shortcut stops the save before the login item changes"
        );

        let refused = library.save_settings(&settings, |_| Err("Could not update launch at login: no".into()));
        assert_eq!(refused.unwrap_err(), "Could not update launch at login: no");
        assert!(library.settings().sounds, "nothing is stored when the login item fails");

        library.save_settings(&settings, record).unwrap();
        assert_eq!(asked.get(), Some(false));
        assert!(!library.settings().sounds);
    }

    #[test]
    fn words_snippets_notes_and_rules() {
        let library = library("library-words");
        library.add_word("sumed", "Sumedh").unwrap();
        let words = library.dictionary().unwrap();
        assert_eq!((words[0].term.as_str(), words[0].source.as_str()), ("Sumedh", "manual"));
        library.remove_word(words[0].id).unwrap();
        assert!(library.dictionary().unwrap().is_empty());

        library.store().suggest("tory", "Tauri", 3).unwrap();
        let suggestion = library.suggestions().unwrap()[0].id;
        library.resolve_suggestion(suggestion, true).unwrap();
        assert!(library.suggestions().unwrap().is_empty());
        assert_eq!(library.dictionary().unwrap()[0].source, "teacher");

        let id = library.save_snippet(None, "my email", "me@example.com").unwrap();
        assert_eq!(library.snippets().unwrap()[0].expansion, "me@example.com");
        library.delete_snippet(id).unwrap();
        assert!(library.snippets().unwrap().is_empty());

        let id = library.save_note(None, "Title", "Body").unwrap();
        assert_eq!(library.notes().unwrap()[0].updated_at, clock().now);
        library.delete_note(id).unwrap();
        assert!(library.notes().unwrap().is_empty());

        let rule = Rule {
            pattern: "slack".into(),
            category: Category::Personal,
        };
        library.save_rules(std::slice::from_ref(&rule)).unwrap();
        assert_eq!(library.rules(), vec![rule]);
    }
}
