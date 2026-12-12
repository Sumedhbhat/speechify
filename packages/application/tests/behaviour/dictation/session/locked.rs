use super::{cancelled, finish, start, stop};
use speechify_application::dictation::{Effect, Event, Session, TAP_MS};
use speechify_application::shortcuts::Bind::*;
use Event::*;

fn locked() -> Session {
    let mut s = Session::new();
    assert_eq!(s.handle(Down(HandsFree), 0), start(false, true));
    s
}

#[test]
fn any_starting_press_after_a_moment_stops_the_recording() {
    for event in [Down(PushToTalk), Down(HandsFree), Down(Command), BarClick] {
        let mut s = locked();
        assert_eq!(s.handle(event, TAP_MS), stop(false), "{event:?}");
        assert!(s.is_busy());
    }
}

#[test]
fn a_starting_press_right_after_locking_cancels_with_undo() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Up(PushToTalk), 100);
    s.handle(Down(PushToTalk), 200);
    s.handle(Up(PushToTalk), 300);
    assert_eq!(s.handle(Down(PushToTalk), 400), cancelled());
    assert_eq!(s.handle(Undo, 500), vec![Effect::Retry]);
}

#[test]
fn letting_go_of_keys_keeps_recording() {
    let mut s = locked();
    for key in [PushToTalk, HandsFree, Command] {
        assert_eq!(s.handle(Up(key), 1000), vec![], "{key:?}");
    }
    assert_eq!(s.handle(Tick, 2000), vec![]);
    assert_eq!(s.handle(Undo, 2100), vec![]);
    assert!(s.is_recording());
}

#[test]
fn cancel_or_the_bars_cancel_discards_and_offers_undo() {
    for event in [Down(Cancel), BarCancel] {
        let mut s = locked();
        assert_eq!(s.handle(event, 6000), cancelled(), "{event:?}");
        assert!(!s.is_recording());
    }
}

#[test]
fn clicking_the_bar_starts_and_stops_hands_free() {
    let mut s = Session::new();
    assert_eq!(s.handle(BarClick, 4000), start(false, true));
    assert_eq!(s.handle(BarClick, 7000), stop(false));
    finish(&mut s, 7100);
    assert!(!s.is_busy() && !s.is_recording());
}
