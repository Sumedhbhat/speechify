use crate::fakes::{card, listening, notice, rig};
use serde_json::json;
use speechify_application::services::Bar;

#[test]
fn a_dictation_shows_listening_processing_then_done() {
    let mut rig = rig(&["hello team"]);
    rig.dictate();
    assert_eq!(
        rig.bars(),
        [listening(false, false), Bar::Processing, Bar::Done { words: 2 }]
    );
}

#[test]
fn the_bar_reaches_the_page_tagged_by_its_state() {
    let shown = |bar: Bar| serde_json::to_value(bar).unwrap();
    assert_eq!(shown(Bar::Idle), json!({"state": "idle"}));
    assert_eq!(
        shown(listening(true, false)),
        json!({"state": "listening", "command": true, "locked": false})
    );
    assert_eq!(shown(Bar::Processing), json!({"state": "processing"}));
    assert_eq!(shown(Bar::Done { words: 3 }), json!({"state": "done", "words": 3}));
    assert_eq!(
        shown(card("text", "why")),
        json!({"state": "card", "text": "text", "message": "why"})
    );
    assert_eq!(
        shown(notice("hi", true, false)),
        json!({"state": "notice", "message": "hi", "error": true, "undo": false})
    );
}
