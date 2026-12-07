use crate::fakes::{card, rig, target};
use speechify_application::services::Focus;
use speechify_application::shortcuts::Bind;
use speechify_core::context::{categorize, restore_delay_ms, Category, Os, PasteKeys};
use speechify_core::store::Outcome;

fn switch_while_speaking(from: (&str, &str), to: (&str, &str)) -> crate::fakes::Rig {
    let mut rig = rig(&["meeting moved to four"]);
    rig.desk().target = target(from.0, from.1, "first");
    rig.press(Bind::PushToTalk);
    rig.wait(2000);
    rig.desk().target = target(to.0, to.1, "second");
    rig.release(Bind::PushToTalk);
    rig
}

#[test]
fn text_is_pasted_with_the_keys_and_clipboard_delay_the_destination_needs() {
    let mut rig = rig(&["hello there"]);
    rig.dictate();
    let (text, keys, delay) = rig.desk().pastes[0].clone();
    assert_eq!(text, "Hello there ");
    assert_eq!(keys, categorize(&crate::fakes::slack(), &[]).paste_keys(Os::current()));
    assert_eq!(delay, restore_delay_ms(&crate::fakes::slack(), Os::current()));
}

#[test]
fn a_terminal_gets_its_own_paste_keys() {
    let mut rig = rig(&["ls dash la"]);
    let terminal = target("Windows Terminal", "WindowsTerminal.exe", "pwsh");
    rig.desk().target = terminal.clone();
    rig.dictate();
    let (_, keys, delay) = rig.desk().pastes[0].clone();
    assert_eq!(categorize(&terminal, &[]), Category::Terminal);
    assert_eq!(keys, Category::Terminal.paste_keys(Os::current()));
    assert_eq!(delay, restore_delay_ms(&terminal, Os::current()));
    if Os::current() == Os::Linux {
        assert_eq!(keys, PasteKeys::WithShift);
    }
}

#[test]
fn text_is_not_typed_into_an_app_the_user_switched_to() {
    let mut rig = switch_while_speaking(("Slack", "slack.exe"), ("WhatsApp", "whatsapp.exe"));
    assert!(rig.pasted().is_empty());
    assert_eq!(
        rig.last_bar(),
        card(
            "Meeting moved to four.",
            "You switched away from Slack, so this was not typed"
        )
    );
    assert_eq!(rig.last().outcome, Outcome::Copied);
    rig.tap(Bind::PasteLast);
    assert_eq!(rig.pasted(), ["Meeting moved to four."]);
}

#[test]
fn another_window_of_the_same_program_still_gets_the_text() {
    let rig = switch_while_speaking(("Slack", "Slack.EXE"), ("Slack", "slack.exe"));
    assert_eq!(rig.pasted().len(), 1);
}

#[test]
fn a_program_with_the_same_name_but_another_process_does_not() {
    let rig = switch_while_speaking(("Slack", "slack.exe"), ("Slack", "teams.exe"));
    assert!(rig.pasted().is_empty());
}

#[test]
fn without_a_process_apps_are_matched_by_name() {
    let rig = switch_while_speaking(("notes", "notes.app"), ("Notes", ""));
    assert_eq!(rig.pasted().len(), 1);
    let rig = switch_while_speaking(("Notes", ""), ("Mail", ""));
    assert_eq!(
        rig.last_bar(),
        card(
            "Meeting moved to four.",
            "You switched away from Notes, so this was not typed"
        )
    );
}

#[test]
fn an_app_without_a_name_is_called_that_app() {
    let rig = switch_while_speaking(("", ""), ("Mail", ""));
    assert_eq!(
        rig.last_bar(),
        card(
            "Meeting moved to four.",
            "You switched away from that app, so this was not typed"
        )
    );
}

#[test]
fn with_no_text_field_the_bar_offers_the_text_to_copy() {
    let mut rig = rig(&["note to self buy milk"]);
    rig.desk().focus = Focus::NotEditable;
    rig.dictate();
    assert_eq!(
        rig.last_bar(),
        card("Note to self buy milk.", "Select a text box first, then dictate")
    );
    assert!(rig.pasted().is_empty());
    assert_eq!(rig.last().outcome, Outcome::Copied);
}

#[test]
fn when_focus_cannot_be_told_the_text_is_pasted() {
    let mut rig = rig(&["note to self buy milk"]);
    rig.desk().focus = Focus::Unknown;
    rig.dictate();
    assert_eq!(rig.pasted().len(), 1);
}

#[test]
fn a_paste_that_fails_shows_the_text_and_the_reason() {
    let mut rig = rig(&["second try works"]);
    rig.desk().paste_error = Some("The clipboard is busy".into());
    rig.dictate();
    assert_eq!(rig.last_bar(), card("Second try works.", "The clipboard is busy"));
    assert_eq!(rig.last().outcome, Outcome::Copied);
}

#[test]
fn a_spoken_press_enter_presses_enter_after_pasting() {
    let mut rig = rig(&["search for flights press enter"]);
    rig.set(|settings| settings.press_enter = true);
    rig.dictate();
    let log = rig.log();
    assert_eq!(log[log.len() - 2..], ["paste:Search for flights. ", "enter"]);
}

#[test]
fn saying_only_press_enter_presses_enter_without_pasting() {
    let mut rig = rig(&["press enter"]);
    rig.set(|settings| settings.press_enter = true);
    rig.dictate();
    assert_eq!(rig.last_log(), "enter");
    assert!(rig.pasted().is_empty());
}
