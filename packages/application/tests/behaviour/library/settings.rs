use crate::fakes::library;
use speechify_application::library::Rule;
use speechify_core::context::Category;

#[test]
fn an_unusable_shortcut_stops_the_save_before_the_login_item_changes() {
    let library = library("library-settings-shortcut");
    let mut bad = library.settings();
    bad.hotkeys.push_to_talk = "Nonsense+Key".into();
    bad.sounds = false;
    let asked = std::cell::Cell::new(None);
    assert!(library
        .save_settings(&bad, |on| {
            asked.set(Some(on));
            Ok(())
        })
        .is_err());
    assert_eq!(asked.get(), None);
    assert!(library.settings().sounds);
}

#[test]
fn nothing_is_stored_when_the_login_item_cannot_change() {
    let library = library("library-settings-login");
    let mut settings = library.settings();
    settings.sounds = false;
    let refused = library.save_settings(&settings, |_| Err("Could not update launch at login: no".into()));
    assert_eq!(refused.unwrap_err(), "Could not update launch at login: no");
    assert!(library.settings().sounds);
}

#[test]
fn settings_are_checked_then_applied_then_stored() {
    let library = library("library-settings");
    let mut settings = library.settings();
    settings.launch_at_login = false;
    settings.sounds = false;
    let asked = std::cell::Cell::new(None);
    library
        .save_settings(&settings, |on| {
            asked.set(Some(on));
            Ok(())
        })
        .unwrap();
    assert_eq!(asked.get(), Some(false));
    assert!(!library.settings().sounds);
}

#[test]
fn rules_for_destinations_are_saved_and_read_back() {
    let library = library("library-rules");
    assert!(library.rules().is_empty());
    let rule = Rule {
        pattern: "slack".into(),
        category: Category::Personal,
    };
    library.save_rules(std::slice::from_ref(&rule)).unwrap();
    assert_eq!(library.rules(), vec![rule]);
}
