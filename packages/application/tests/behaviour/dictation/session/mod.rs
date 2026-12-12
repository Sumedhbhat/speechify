mod busy;
mod held;
mod idle;
mod locked;
mod tap_wait;

use speechify_application::dictation::{Effect, Event, Notice, Session, LIMIT_MS, TAP_MS, WARN_MS};
use speechify_application::shortcuts::Bind::*;
use Event::*;

pub fn start(command: bool, locked: bool) -> Vec<Effect> {
    vec![Effect::Start, Effect::Mode { command, locked }]
}

pub fn mode(command: bool, locked: bool) -> Vec<Effect> {
    vec![Effect::Mode { command, locked }]
}

pub fn cancelled() -> Vec<Effect> {
    vec![Effect::Discard { keep: true }, Effect::Notice(Notice::Cancelled)]
}

pub fn stop(command: bool) -> Vec<Effect> {
    vec![Effect::Stop { command }]
}

pub fn finish(session: &mut Session, now: u64) {
    assert_eq!(session.handle(Finished, now), vec![]);
}

#[test]
fn a_new_session_is_idle_and_the_default_is_the_same() {
    for session in [Session::new(), Session::default()] {
        assert!(!session.is_recording());
        assert!(!session.awaits_tap());
        assert!(!session.is_busy());
    }
}

#[test]
fn paste_last_waits_until_every_key_is_let_go() {
    let mut s = Session::new();
    assert_eq!(s.handle(Released, 0), vec![]);
    assert_eq!(s.handle(Down(PasteLast), 10), vec![]);
    assert_eq!(s.handle(Released, 50), vec![Effect::PasteLast]);
    assert_eq!(s.handle(Released, 60), vec![]);
}

#[test]
fn copy_last_waits_until_every_key_is_let_go() {
    let mut s = Session::new();
    assert_eq!(s.handle(Down(CopyLast), 70), vec![]);
    assert_eq!(s.handle(Released, 80), vec![Effect::CopyLast]);
    assert_eq!(s.handle(Released, 90), vec![]);
}

#[test]
fn copy_comes_before_paste_when_both_were_pressed() {
    let mut s = Session::new();
    s.handle(Down(PasteLast), 0);
    s.handle(Down(CopyLast), 10);
    assert_eq!(s.handle(Released, 20), vec![Effect::CopyLast, Effect::PasteLast]);
}

#[test]
fn paste_and_copy_last_are_ignored_while_recording() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 100);
    assert_eq!(s.handle(Down(PasteLast), 200), vec![]);
    assert_eq!(s.handle(Down(CopyLast), 210), vec![]);
    assert_eq!(s.handle(Released, 300), vec![]);
    assert!(s.is_recording());
}

#[test]
fn paste_and_copy_last_work_while_the_last_dictation_is_processing() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    s.handle(BarClick, 3000);
    assert!(s.is_busy());
    s.handle(Down(PasteLast), 3100);
    s.handle(Down(CopyLast), 3110);
    assert_eq!(s.handle(Released, 3200), vec![Effect::CopyLast, Effect::PasteLast]);
}

#[test]
fn the_press_that_stops_hands_free_does_not_echo_into_a_new_recording() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    assert_eq!(s.handle(Down(PushToTalk), 5000), stop(false));
    finish(&mut s, 5100);
    assert_eq!(s.handle(Down(PushToTalk), 5200), vec![]);
    assert_eq!(s.handle(Down(HandsFree), 5300), vec![]);
    assert_eq!(s.handle(Down(Command), 5400), vec![]);
    assert_eq!(s.handle(Down(PushToTalk), 5000 + TAP_MS), start(false, false));
}

#[test]
fn letting_go_of_the_stopping_key_extends_the_quiet_time_once() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    s.handle(Down(PushToTalk), 5000);
    finish(&mut s, 5100);
    assert_eq!(s.handle(Up(PushToTalk), 5200), vec![]);
    assert_eq!(s.handle(Down(HandsFree), 5600), vec![]);
    assert_eq!(s.handle(Up(HandsFree), 5650), vec![]);
    assert_eq!(s.handle(Down(HandsFree), 5200 + TAP_MS - 1), vec![]);
    assert_eq!(s.handle(Down(PushToTalk), 5200 + TAP_MS), start(false, false));
}

#[test]
fn a_release_after_the_quiet_time_is_an_ordinary_release() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    s.handle(Down(PushToTalk), 5000);
    finish(&mut s, 5100);
    assert_eq!(s.handle(Up(PushToTalk), 5000 + TAP_MS), vec![]);
    assert_eq!(s.handle(Down(HandsFree), 5000 + TAP_MS + 1), start(false, true));
}

#[test]
fn a_bar_click_is_never_swallowed_as_an_echo() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    s.handle(Down(PushToTalk), 5000);
    finish(&mut s, 5100);
    assert_eq!(s.handle(BarClick, 5200), start(false, true));
}

#[test]
fn a_held_recording_warns_at_nineteen_minutes_once_and_stops_at_twenty() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    assert_eq!(s.handle(Tick, WARN_MS - 1), vec![]);
    assert_eq!(s.handle(Tick, WARN_MS), vec![Effect::Notice(Notice::LimitWarning)]);
    assert_eq!(s.handle(Tick, WARN_MS + 1000), vec![]);
    assert_eq!(
        s.handle(Tick, LIMIT_MS),
        vec![Effect::Notice(Notice::LimitReached), Effect::Stop { command: false }]
    );
    assert!(s.is_busy());
}

#[test]
fn a_locked_recording_warns_at_nineteen_minutes_once_and_stops_at_twenty() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    assert_eq!(s.handle(Tick, WARN_MS), vec![Effect::Notice(Notice::LimitWarning)]);
    assert_eq!(s.handle(Tick, WARN_MS + 1000), vec![]);
    assert_eq!(
        s.handle(Tick, LIMIT_MS),
        vec![Effect::Notice(Notice::LimitReached), Effect::Stop { command: false }]
    );
}

#[test]
fn a_command_that_reaches_the_limit_stops_as_a_command() {
    let mut s = Session::new();
    s.handle(Down(Command), 0);
    assert_eq!(
        s.handle(Tick, LIMIT_MS),
        vec![Effect::Notice(Notice::LimitReached), Effect::Stop { command: true }]
    );
}

#[test]
fn the_limit_counts_from_the_first_press_even_after_locking() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Down(HandsFree), 600_000);
    assert_eq!(s.handle(Tick, WARN_MS), vec![Effect::Notice(Notice::LimitWarning)]);
}

#[test]
fn locking_after_the_warning_does_not_warn_again() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Tick, WARN_MS);
    s.handle(Down(HandsFree), WARN_MS + 10);
    assert_eq!(s.handle(Tick, WARN_MS + 1000), vec![]);
}

#[test]
fn a_cancelled_recording_can_be_undone_once() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    assert_eq!(s.handle(Down(Cancel), 100), cancelled());
    assert!(!s.is_recording());
    assert_eq!(s.handle(Undo, 500), vec![Effect::Retry]);
    assert!(s.is_busy());
    finish(&mut s, 600);
    assert_eq!(s.handle(Undo, 700), vec![]);
}
