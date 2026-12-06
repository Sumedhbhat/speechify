use speechify_application::dictation::{Effect, Event, Notice, Session, LATE_MS, LIMIT_MS, TAP_MS, WARN_MS};
use speechify_application::shortcuts::Bind;
use Bind::*;
use Event::*;

const START: [Effect; 2] = [
    Effect::Start,
    Effect::Mode {
        command: false,
        locked: false,
    },
];

const START_LOCKED: [Effect; 2] = [
    Effect::Start,
    Effect::Mode {
        command: false,
        locked: true,
    },
];

#[test]
fn hold_to_dictate() {
    let mut s = Session::default();
    assert_eq!(s.handle(Down(PushToTalk), 0), START);
    assert!(s.is_recording());
    assert_eq!(s.handle(Up(HandsFree), 100), vec![]);
    assert_eq!(s.handle(Up(PushToTalk), 2000), vec![Effect::Stop { command: false }]);
    assert!(s.is_busy() && !s.is_recording());
    assert_eq!(
        s.handle(Down(PushToTalk), 2100),
        vec![Effect::Notice(Notice::StillProcessing)]
    );
    assert_eq!(s.handle(Finished, 3000), vec![]);
    assert_eq!(s.handle(Down(PushToTalk), 3100), START);
}

#[test]
fn a_stray_tap_is_discarded() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    assert_eq!(s.handle(Up(PushToTalk), 200), vec![]);
    assert_eq!(s.handle(Tick, 400), vec![]);
    assert_eq!(s.handle(Tick, 700 + LATE_MS - 1), vec![]);
    assert_eq!(s.handle(Tick, 700 + LATE_MS), vec![Effect::Discard { keep: false }]);
    assert_eq!(s.handle(Undo, 800), vec![]);
}

#[test]
fn double_tap_locks_and_a_later_press_stops() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Up(PushToTalk), 150);
    assert_eq!(
        s.handle(Down(PushToTalk), 300),
        vec![Effect::Mode {
            command: false,
            locked: true
        }]
    );
    assert_eq!(s.handle(Up(PushToTalk), 400), vec![]);
    assert_eq!(s.handle(Tick, 5000), vec![]);
    assert_eq!(s.handle(Down(PushToTalk), 9000), vec![Effect::Stop { command: false }]);
}

#[test]
fn a_double_tap_shortcut_locks_from_a_tap_and_stops_without_restarting() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Up(PushToTalk), 80);
    assert_eq!(
        s.handle(Down(HandsFree), 200),
        vec![Effect::Mode {
            command: false,
            locked: true
        }]
    );
    assert_eq!(s.handle(Down(PushToTalk), 5000), vec![Effect::Stop { command: false }]);
    assert_eq!(s.handle(Down(PushToTalk), 5200), vec![]);
    s.handle(Finished, 5300);
    assert_eq!(s.handle(Down(HandsFree), 5400), vec![]);
    assert_eq!(s.handle(Down(HandsFree), 5000 + TAP_MS), START_LOCKED);
}

#[test]
fn the_second_tap_after_a_slow_stopping_tap_does_not_restart() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    assert_eq!(s.handle(Down(PushToTalk), 5000), vec![Effect::Stop { command: false }]);
    s.handle(Finished, 5100);
    assert_eq!(s.handle(Up(PushToTalk), 5200), vec![]);
    assert_eq!(s.handle(Down(HandsFree), 5600), vec![]);
    assert_eq!(s.handle(Up(HandsFree), 5650), vec![]);
    assert_eq!(s.handle(Down(PushToTalk), 5200 + TAP_MS), START);
}

#[test]
fn a_third_quick_press_cancels_with_undo() {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Up(PushToTalk), 100);
    s.handle(Down(PushToTalk), 200);
    s.handle(Up(PushToTalk), 300);
    assert_eq!(
        s.handle(Down(PushToTalk), 400),
        vec![Effect::Discard { keep: true }, Effect::Notice(Notice::Cancelled)]
    );
    assert_eq!(s.handle(Undo, 500), vec![Effect::Retry]);
    assert!(s.is_busy());
    assert_eq!(s.handle(Undo, 600), vec![]);
}

#[test]
fn hands_free_from_shortcut_bar_and_mid_hold() {
    let mut s = Session::new();
    assert_eq!(
        s.handle(Down(HandsFree), 0),
        vec![
            Effect::Start,
            Effect::Mode {
                command: false,
                locked: true
            }
        ]
    );
    assert_eq!(s.handle(BarClick, 3000), vec![Effect::Stop { command: false }]);
    s.handle(Finished, 3500);
    assert_eq!(
        s.handle(BarClick, 4000),
        vec![
            Effect::Start,
            Effect::Mode {
                command: false,
                locked: true
            }
        ]
    );
    assert_eq!(
        s.handle(BarCancel, 6000),
        vec![Effect::Discard { keep: true }, Effect::Notice(Notice::Cancelled)]
    );
    s.handle(Down(PushToTalk), 7000);
    assert_eq!(
        s.handle(Down(HandsFree), 7300),
        vec![Effect::Mode {
            command: false,
            locked: true
        }]
    );
    assert_eq!(s.handle(Up(PushToTalk), 7400), vec![]);
    assert_eq!(s.handle(Down(HandsFree), 9000), vec![Effect::Stop { command: false }]);
}

#[test]
fn command_mode() {
    let mut s = Session::new();
    assert_eq!(
        s.handle(Down(Command), 0),
        vec![
            Effect::Start,
            Effect::Mode {
                command: true,
                locked: false
            }
        ]
    );
    assert_eq!(s.handle(Up(PushToTalk), 900), vec![]);
    assert_eq!(s.handle(Up(Command), 1000), vec![Effect::Stop { command: true }]);
    s.handle(Finished, 1100);
    s.handle(Down(PushToTalk), 2000);
    assert_eq!(
        s.handle(Down(Command), 2050),
        vec![Effect::Mode {
            command: true,
            locked: false
        }]
    );
    assert_eq!(s.handle(Up(Command), 3000), vec![]);
    assert_eq!(s.handle(Up(PushToTalk), 3100), vec![Effect::Stop { command: true }]);
}

#[test]
fn escape_cancels_every_recording_state() {
    let mut s = Session::new();
    assert_eq!(s.handle(Down(Cancel), 0), vec![]);
    s.handle(Down(PushToTalk), 0);
    assert_eq!(s.handle(Down(Cancel), 100).len(), 2);
    s.handle(Down(PushToTalk), 1000);
    s.handle(Up(PushToTalk), 1100);
    assert_eq!(s.handle(Down(Cancel), 1200).len(), 2);
    assert!(!s.is_recording());
}

#[test]
fn long_sessions_warn_then_stop() {
    let mut s = Session::new();
    s.handle(Down(HandsFree), 0);
    assert_eq!(s.handle(Tick, WARN_MS), vec![Effect::Notice(Notice::LimitWarning)]);
    assert_eq!(s.handle(Tick, WARN_MS + 1000), vec![]);
    assert_eq!(
        s.handle(Tick, LIMIT_MS),
        vec![Effect::Notice(Notice::LimitReached), Effect::Stop { command: false }]
    );
    s.handle(Finished, LIMIT_MS + 1);
    s.handle(Down(PushToTalk), 0);
    assert_eq!(s.handle(Tick, WARN_MS), vec![Effect::Notice(Notice::LimitWarning)]);
    assert_eq!(
        s.handle(Tick, LIMIT_MS),
        vec![Effect::Notice(Notice::LimitReached), Effect::Stop { command: false }]
    );
}

#[test]
fn paste_last_waits_for_keys_to_be_released() {
    let mut s = Session::new();
    assert_eq!(s.handle(Released, 0), vec![]);
    assert_eq!(s.handle(Down(PasteLast), 10), vec![]);
    assert_eq!(s.handle(Released, 50), vec![Effect::PasteLast]);
    assert_eq!(s.handle(Released, 60), vec![]);
    assert_eq!(s.handle(Down(CopyLast), 70), vec![]);
    assert_eq!(s.handle(Released, 80), vec![Effect::CopyLast]);
    s.handle(Down(PushToTalk), 100);
    assert_eq!(s.handle(Down(PasteLast), 200), vec![]);
    assert_eq!(s.handle(Down(CopyLast), 210), vec![]);
    assert_eq!(s.handle(Released, 300), vec![]);
}

#[test]
fn expired_tap_starts_a_fresh_recording_without_a_tick() {
    for event in [Down(PushToTalk), Down(Command), Down(HandsFree), BarClick] {
        let mut s = Session::new();
        s.handle(Down(PushToTalk), 0);
        s.handle(Up(PushToTalk), 100);
        let mut fresh = Session::new();
        let mut expected = vec![Effect::Discard { keep: false }];
        expected.extend(fresh.handle(event, 600));
        assert_eq!(s.handle(event, 600), expected);
        assert!(s.is_recording());
    }
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Up(PushToTalk), 100);
    assert_eq!(
        s.handle(Down(PushToTalk), 800),
        vec![
            Effect::Discard { keep: false },
            Effect::Start,
            Effect::Mode {
                command: false,
                locked: false
            }
        ]
    );
    assert_eq!(s.handle(Up(PushToTalk), 1400), vec![Effect::Stop { command: false }]);
}
