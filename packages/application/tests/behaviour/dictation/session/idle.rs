use super::start;
use speechify_application::dictation::{Effect, Event, Session};
use speechify_application::shortcuts::Bind::*;
use Event::*;

#[test]
fn pressing_push_to_talk_starts_a_held_recording() {
    let mut s = Session::new();
    assert_eq!(s.handle(Down(PushToTalk), 0), start(false, false));
    assert!(s.is_recording());
    assert!(!s.awaits_tap() && !s.is_busy());
}

#[test]
fn pressing_command_starts_a_held_command() {
    let mut s = Session::new();
    assert_eq!(s.handle(Down(Command), 0), start(true, false));
    assert!(s.is_recording());
}

#[test]
fn pressing_hands_free_or_clicking_the_bar_starts_a_locked_recording() {
    for event in [Down(HandsFree), BarClick] {
        let mut s = Session::new();
        assert_eq!(s.handle(event, 0), start(false, true), "{event:?}");
        assert!(s.is_recording());
    }
}

#[test]
fn nothing_else_starts_a_recording() {
    for event in [
        Up(PushToTalk),
        Up(HandsFree),
        Up(Command),
        Down(Cancel),
        BarCancel,
        Undo,
        Tick,
        Finished,
        Released,
    ] {
        let mut s = Session::new();
        assert_eq!(s.handle(event, 0), vec![], "{event:?}");
        assert!(!s.is_recording() && !s.is_busy(), "{event:?}");
    }
}

#[test]
fn undo_retries_only_once_it_has_been_offered() {
    let mut s = Session::new();
    assert_eq!(s.handle(Undo, 0), vec![]);
    s.offer_undo();
    assert_eq!(s.handle(Undo, 10), vec![Effect::Retry]);
    assert!(s.is_busy());
}
