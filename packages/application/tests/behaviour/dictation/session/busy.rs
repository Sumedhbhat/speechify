use super::{finish, start};
use speechify_application::dictation::{Effect, Event, Notice, Session};
use speechify_application::shortcuts::Bind::*;
use Event::*;

fn busy() -> Session {
    let mut s = Session::new();
    s.handle(Down(PushToTalk), 0);
    s.handle(Up(PushToTalk), 2000);
    assert!(s.is_busy());
    s
}

#[test]
fn starting_again_while_processing_says_it_is_still_working() {
    for event in [Down(PushToTalk), Down(HandsFree), Down(Command), BarClick] {
        let mut s = busy();
        assert_eq!(
            s.handle(event, 3000),
            vec![Effect::Notice(Notice::StillProcessing)],
            "{event:?}"
        );
        assert!(s.is_busy());
    }
}

#[test]
fn nothing_else_interrupts_processing() {
    let mut s = busy();
    for event in [Down(Cancel), BarCancel, Undo, Tick, Up(PushToTalk)] {
        assert_eq!(s.handle(event, 3000), vec![], "{event:?}");
    }
    assert!(s.is_busy());
}

#[test]
fn finishing_returns_to_idle_ready_for_the_next_recording() {
    let mut s = busy();
    finish(&mut s, 3000);
    assert!(!s.is_busy() && !s.is_recording());
    assert_eq!(s.handle(Down(PushToTalk), 3100), start(false, false));
}
