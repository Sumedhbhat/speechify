use super::{cancelled, mode, start, stop};
use speechify_application::dictation::{Event, Session, TAP_MS};
use speechify_application::shortcuts::Bind::*;
use Event::*;

fn held() -> Session {
    let mut s = Session::new();
    assert_eq!(s.handle(Down(PushToTalk), 0), start(false, false));
    s
}

#[test]
fn letting_go_after_a_tap_stops_the_recording() {
    let mut s = held();
    assert_eq!(s.handle(Up(PushToTalk), TAP_MS), stop(false));
    assert!(s.is_busy() && !s.is_recording());
}

#[test]
fn letting_go_within_a_tap_waits_for_a_second_tap() {
    let mut s = held();
    assert_eq!(s.handle(Up(PushToTalk), TAP_MS - 1), vec![]);
    assert!(s.awaits_tap() && s.is_recording());
}

#[test]
fn letting_go_of_another_key_keeps_recording() {
    let mut s = held();
    for key in [HandsFree, Command, Cancel, PasteLast, CopyLast] {
        assert_eq!(s.handle(Up(key), 2000), vec![], "{key:?}");
    }
    assert!(s.is_recording() && !s.awaits_tap());
}

#[test]
fn pressing_command_while_holding_turns_it_into_a_command() {
    let mut s = held();
    assert_eq!(s.handle(Down(Command), 50), mode(true, false));
    assert_eq!(s.handle(Up(Command), 1000), vec![]);
    assert_eq!(s.handle(Up(PushToTalk), 1100), stop(true));
}

#[test]
fn a_held_command_stops_when_its_own_key_is_let_go() {
    let mut s = Session::new();
    assert_eq!(s.handle(Down(Command), 0), start(true, false));
    assert_eq!(s.handle(Up(PushToTalk), 900), vec![]);
    assert_eq!(s.handle(Up(Command), 1000), stop(true));
}

#[test]
fn pressing_hands_free_while_holding_locks_the_recording() {
    let mut s = held();
    assert_eq!(s.handle(Down(HandsFree), 300), mode(false, true));
    assert_eq!(s.handle(Up(PushToTalk), 400), vec![]);
    assert!(s.is_recording() && !s.awaits_tap());
    assert_eq!(s.handle(Down(HandsFree), 2000), stop(false));
}

#[test]
fn a_held_command_locks_as_a_command() {
    let mut s = Session::new();
    s.handle(Down(Command), 0);
    assert_eq!(s.handle(Down(HandsFree), 300), mode(true, true));
}

#[test]
fn cancel_or_the_bars_cancel_discards_and_offers_undo() {
    for event in [Down(Cancel), BarCancel] {
        let mut s = held();
        assert_eq!(s.handle(event, 100), cancelled(), "{event:?}");
        assert!(!s.is_recording());
    }
}

#[test]
fn clicking_the_bar_or_pressing_push_to_talk_again_does_nothing() {
    let mut s = held();
    assert_eq!(s.handle(BarClick, 1000), vec![]);
    assert_eq!(s.handle(Down(PushToTalk), 1100), vec![]);
    assert_eq!(s.handle(Undo, 1200), vec![]);
    assert_eq!(s.handle(Finished, 1300), vec![]);
    assert!(s.is_recording());
}
