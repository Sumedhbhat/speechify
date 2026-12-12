use crate::fakes::{listening, rig};
use speechify_application::services::Bar;
use speechify_application::shortcuts::Bind;
use speechify_core::llm::Scripted;

#[test]
fn letting_go_stops_the_microphone_chimes_and_processes_what_was_heard() {
    let mut rig = rig(&["hello team the build is green"]);
    rig.dictate();
    assert_eq!(
        rig.log(),
        [
            "start:",
            "chime:Start",
            "stop",
            "chime:Stop",
            "paste:Hello team the build is green. "
        ]
    );
    assert_eq!(
        rig.bars(),
        [listening(false, false), Bar::Processing, Bar::Done { words: 6 }]
    );
    assert!(rig.app.is_idle());
}

#[test]
fn an_ordinary_dictation_never_reads_the_selection() {
    let mut rig = rig(&["just words"]);
    rig.dictate();
    assert_eq!(rig.desk().selection_reads, 0);
}

#[test]
fn a_command_reads_the_selection_when_it_stops() {
    let mut rig = rig(&["make it formal"]);
    rig.app.engines.llm = Some(Scripted::new(vec![Ok("Selected words, formally.".into())]));
    rig.press(Bind::Command);
    rig.wait(1000);
    rig.desk().selected = "the words selected by now".into();
    rig.release(Bind::Command);
    assert_eq!(rig.desk().selection_reads, 1);
    let seen = rig.app.engines.llm.as_ref().unwrap().seen.borrow().clone();
    assert!(seen[0].1.contains("the words selected by now"));
}

#[test]
fn the_next_dictation_can_start_as_soon_as_one_is_done() {
    let mut rig = rig(&["first", "second"]);
    rig.dictate();
    rig.dictate();
    assert_eq!(rig.pasted(), ["First ", "Second "]);
}
