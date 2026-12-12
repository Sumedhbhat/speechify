use crate::fakes::{card, rig, target};
use speechify_core::context::{restore_delay_ms, Category, Os};

#[test]
fn each_paste_carries_the_keys_and_the_time_to_restore_the_clipboard() {
    let mut rig = rig(&["dear team the report is attached"]);
    let outlook = target("Outlook", "outlook.exe", "Inbox");
    rig.desk().target = outlook.clone();
    rig.dictate();
    let (_, keys, delay) = rig.desk().pastes[0].clone();
    assert_eq!(keys, Category::Email.paste_keys(Os::current()));
    assert_eq!(delay, restore_delay_ms(&outlook, Os::current()));
}

#[test]
fn enter_is_pressed_only_when_asked_for() {
    let mut rig = rig(&["search for flights press enter", "search for hotels press enter"]);
    rig.dictate();
    assert!(!rig.log().contains(&"enter".to_string()));
    rig.set(|settings| settings.press_enter = true);
    rig.dictate();
    assert_eq!(rig.last_log(), "enter");
}

#[test]
fn a_failed_paste_leaves_the_text_on_the_bar() {
    let mut rig = rig(&["keep this text"]);
    rig.desk().paste_error = Some("Paste was blocked".into());
    rig.dictate();
    assert_eq!(rig.last_bar(), card("Keep this text.", "Paste was blocked"));
}
