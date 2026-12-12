use crate::fakes::{listening, notice, rig};
use speechify_application::dictation::{Event, WARN_MS};
use speechify_application::shortcuts::Bind;

#[test]
fn a_long_recording_is_warned_a_minute_before_the_limit_then_transcribed() {
    let mut rig = rig(&["long talk"]);
    rig.app.handle(Event::BarClick);
    assert_eq!(rig.last_bar(), listening(false, true));
    rig.wait(WARN_MS);
    rig.tick();
    assert_eq!(
        rig.last_bar(),
        notice("One minute left: dictations can be up to 20 minutes", false, false)
    );
    rig.wait(60_000);
    rig.tick();
    assert!(rig.bars().contains(&notice(
        "Reached the 20-minute limit; transcribing what you said",
        false,
        false
    )));
    assert_eq!(rig.pasted(), ["Long talk "]);
    assert!(rig.app.is_idle());
}

#[test]
fn a_cancel_says_so_and_offers_undo() {
    let mut rig = rig(&[]);
    rig.press(Bind::HandsFree);
    rig.wait(1000);
    rig.press(Bind::Cancel);
    assert_eq!(rig.last_bar(), notice("Dictation cancelled", false, true));
}

#[test]
fn starting_while_still_processing_says_so() {
    let mut rig = rig(&[]);
    rig.app.session_mut().handle(Event::Down(Bind::HandsFree), 0);
    rig.app.session_mut().handle(Event::BarClick, 5000);
    rig.wait(6000);
    rig.press(Bind::PushToTalk);
    assert_eq!(
        rig.bars(),
        [notice("Still working on your last dictation", false, false)]
    );
    assert!(!rig.app.is_idle());
    assert!(rig.app.review_if_due(true, &|| true).is_none());
}
