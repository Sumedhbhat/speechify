use super::{cancelled, mode, start, stop};
use speechify_application::dictation::{Effect, Event, Notice, Session, TAP_MS, WARN_MS};
use speechify_application::shortcuts::Bind::*;
use Event::*;

fn tapped(by: speechify_application::shortcuts::Bind) -> Session {
    let mut s = Session::new();
    s.handle(Down(by), 0);
    assert_eq!(s.handle(Up(by), 100), vec![]);
    assert!(s.awaits_tap());
    s
}

#[test]
fn a_second_press_within_the_tap_window_locks_the_recording() {
    for second in [Down(PushToTalk), Down(HandsFree), Down(Command), BarClick] {
        let mut s = tapped(PushToTalk);
        assert_eq!(s.handle(second, 300), mode(false, true), "{second:?}");
        assert!(s.is_recording() && !s.awaits_tap());
    }
}

#[test]
fn a_tapped_command_locks_as_a_command() {
    let mut s = tapped(Command);
    assert_eq!(s.handle(Down(Command), 300), mode(true, true));
    assert_eq!(s.handle(Down(Command), 2000), stop(true));
}

#[test]
fn a_locked_double_tap_stops_on_a_later_press() {
    let mut s = tapped(PushToTalk);
    s.handle(Down(PushToTalk), 300);
    assert_eq!(s.handle(Up(PushToTalk), 400), vec![]);
    assert_eq!(s.handle(Tick, 5000), vec![]);
    assert_eq!(s.handle(Down(PushToTalk), 9000), stop(false));
}

#[test]
fn a_press_after_the_window_drops_the_tap_and_starts_afresh() {
    for (event, fresh) in [
        (Down(PushToTalk), start(false, false)),
        (Down(Command), start(true, false)),
        (Down(HandsFree), start(false, true)),
        (BarClick, start(false, true)),
    ] {
        let mut s = tapped(PushToTalk);
        let mut expected = vec![Effect::Discard { keep: false }];
        expected.extend(fresh);
        assert_eq!(s.handle(event, 100 + TAP_MS), expected, "{event:?}");
        assert!(s.is_recording() && !s.awaits_tap());
    }
}

#[test]
fn a_fresh_recording_after_a_dropped_tap_is_an_ordinary_hold() {
    let mut s = tapped(PushToTalk);
    s.handle(Down(PushToTalk), 800);
    assert_eq!(s.handle(Up(PushToTalk), 1400), stop(false));
}

#[test]
fn a_lone_tap_is_dropped_a_little_after_the_window_closes() {
    let mut s = tapped(PushToTalk);
    assert_eq!(s.handle(Tick, 100 + TAP_MS), vec![]);
    assert!(s.awaits_tap());
    assert_eq!(
        s.handle(Tick, 100 + TAP_MS + 1000),
        vec![Effect::Discard { keep: false }]
    );
    assert!(!s.is_recording());
    assert_eq!(s.handle(Undo, 2000), vec![]);
}

#[test]
fn cancelling_a_tap_offers_undo() {
    for event in [Down(Cancel), BarCancel] {
        let mut s = tapped(PushToTalk);
        assert_eq!(s.handle(event, 200), cancelled(), "{event:?}");
        assert_eq!(s.handle(Undo, 300), vec![Effect::Retry]);
    }
}

#[test]
fn other_keys_while_waiting_change_nothing() {
    let mut s = tapped(PushToTalk);
    assert_eq!(s.handle(Up(PushToTalk), 150), vec![]);
    assert_eq!(s.handle(Undo, 160), vec![]);
    assert_eq!(s.handle(Finished, 170), vec![]);
    assert!(s.awaits_tap());
}

#[test]
fn a_recording_locked_by_double_tap_counts_its_limit_from_the_first_press() {
    let mut s = tapped(PushToTalk);
    s.handle(Down(PushToTalk), 300);
    assert_eq!(s.handle(Tick, WARN_MS), vec![Effect::Notice(Notice::LimitWarning)]);
}
