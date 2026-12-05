use speechify_application::library::{Library, Rule};
use speechify_core::context::Category;
use speechify_core::store::Clock;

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
    library.set_data_dir(library.data_dir().join("missing"));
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
