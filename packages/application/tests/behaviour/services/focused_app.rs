use crate::fakes::{card, rig, target};
use speechify_application::services::Focus;
use speechify_application::shortcuts::Bind;
use speechify_core::context::Category;

#[test]
fn the_focused_app_decides_the_category_kept_with_the_dictation() {
    let mut rig = rig(&["hello"]);
    rig.desk().target = target("Visual Studio Code", "code.exe", "main.rs");
    rig.dictate();
    assert_eq!(rig.last().category, Category::Code);
    assert_eq!(rig.last().process, "code.exe");
}

#[test]
fn a_user_rule_for_the_app_wins_over_the_built_in_category() {
    let mut rig = rig(&["hello"]);
    rig.library
        .save_rules(&[speechify_application::library::Rule {
            pattern: "slack".into(),
            category: Category::Email,
        }])
        .unwrap();
    rig.dictate();
    assert_eq!(rig.last().category, Category::Email);
}

#[test]
fn focus_is_checked_only_when_text_is_ready() {
    let mut rig = rig(&["note to self"]);
    rig.press(Bind::PushToTalk);
    rig.desk().focus = Focus::NotEditable;
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    assert_eq!(
        rig.last_bar(),
        card("Note to self.", "Select a text box first, then dictate")
    );
}

#[test]
fn the_selection_is_read_only_for_commands() {
    let mut rig = rig(&["plain words", "make it formal"]);
    rig.app.engines.llm = Some(speechify_core::llm::Scripted::new(vec![Ok("Formal.".into())]));
    rig.dictate();
    assert_eq!(rig.desk().selection_reads, 0);
    rig.press(Bind::Command);
    rig.wait(1500);
    rig.release(Bind::Command);
    assert_eq!(rig.desk().selection_reads, 1);
}
