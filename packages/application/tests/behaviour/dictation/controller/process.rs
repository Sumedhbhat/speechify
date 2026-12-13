use crate::fakes::{card, notice, rig};
use speechify_application::services::{Bar, Focus};
use speechify_application::shortcuts::Bind;
use speechify_core::llm::Scripted;
use speechify_core::store::{Ending, Outcome};
use speechify_core::trace::Stage;

#[test]
fn a_dictation_is_shown_as_processing_then_done_with_its_word_count() {
    let mut rig = rig(&["hello team the build is green"]);
    rig.dictate();
    let bars = rig.bars();
    assert_eq!(bars[bars.len() - 2..], [Bar::Processing, Bar::Done { words: 6 }]);
}

#[test]
fn a_pasted_dictation_is_kept_with_its_destination_and_timings() {
    let mut rig = rig(&["hello team the build is green"]);
    rig.dictate();
    let saved = rig.last();
    assert_eq!(
        (saved.app.as_str(), saved.outcome, saved.words),
        ("Slack", Outcome::Pasted, 6)
    );
    let stages: Vec<Stage> = saved
        .trace
        .iter()
        .filter(|span| span.at_ms >= 0)
        .map(|span| span.stage)
        .collect();
    for stage in [Stage::Stop, Stage::Load, Stage::Speech, Stage::Cleanup, Stage::Paste] {
        assert!(stages.contains(&stage), "{stage:?} in {stages:?}");
    }
    assert_eq!(saved.trace.last().unwrap().stage, Stage::Paste);
}

#[test]
fn silence_asks_whether_the_microphone_is_muted() {
    let mut rig = rig(&["[BLANK_AUDIO]"]);
    rig.desk().audio = vec![0.0; 32_000];
    rig.dictate();
    assert_eq!(
        rig.last_bar(),
        notice("No speech heard. Is your microphone muted?", true, false)
    );
    let attempt = &rig.attempts()[0];
    assert_eq!(attempt.ending, Ending::Silent);
    assert_eq!(attempt.duration_ms, 2000);
    assert!(attempt.trace.iter().any(|span| span.stage == Stage::Speech));
}

#[test]
fn speech_with_no_words_is_not_caught() {
    let mut rig = rig(&["[BLANK_AUDIO]"]);
    rig.dictate();
    assert_eq!(rig.last_bar(), notice("Didn't catch that", false, false));
    let attempt = &rig.attempts()[0];
    assert_eq!(attempt.ending, Ending::Nothing);
    assert!(attempt.trace.iter().any(|span| span.stage == Stage::Piece));
    assert!(rig.history().is_empty());
}

#[test]
fn a_failure_chimes_explains_and_offers_undo() {
    let mut rig = rig(&[]);
    rig.app.engines.broken = Some("The speech model is still downloading".into());
    rig.dictate();
    assert_eq!(
        rig.last_bar(),
        notice("The speech model is still downloading", true, true)
    );
    assert_eq!(rig.last_log(), "chime:Error");
    let attempt = &rig.attempts()[0];
    assert_eq!(attempt.ending, Ending::Failed);
    assert_eq!(attempt.error, "The speech model is still downloading");
    let stages: Vec<Stage> = attempt.trace.iter().map(|span| span.stage).collect();
    assert_eq!(stages, [Stage::Stop, Stage::Load]);
}

#[test]
fn a_failure_is_silent_when_sounds_are_off() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.sounds = false);
    rig.app.engines.broken = Some("broken".into());
    rig.dictate();
    assert!(!rig.log().iter().any(|entry| entry.starts_with("chime")));
}

#[test]
fn a_command_sends_the_selection_to_the_model_and_pastes_its_answer() {
    let mut rig = rig(&["make it formal"]);
    rig.app.engines.llm = Some(Scripted::new(vec![Ok("Selected words, formally.".into())]));
    rig.press(Bind::Command);
    rig.wait(1500);
    rig.release(Bind::Command);
    assert_eq!(rig.pasted(), ["Selected words, formally."]);
    let seen = rig.app.engines.llm.as_ref().unwrap().seen.borrow().clone();
    assert!(seen[0].1.contains("selected words"));
    assert!(rig.last().command);
}

#[test]
fn a_failing_language_model_is_rested_and_ordinary_cleanup_is_used_meanwhile() {
    let raw = "please send the report to the team tomorrow";
    let mut rig = rig(&[raw, raw, raw, raw]);
    rig.set(|settings| settings.rewrite.enabled = true);
    rig.app.engines.llm = Some(Scripted::new(vec![
        Err("timeout".into()),
        Err("timeout".into()),
        Ok("Please send the report to the team tomorrow.".into()),
    ]));
    rig.dictate();
    assert_eq!(rig.app.rewrite_retry_at_ms(), None);
    rig.dictate();
    let retry = rig.app.rewrite_retry_at_ms().unwrap();
    rig.dictate();
    assert_eq!(rig.app.engines.llm_seen(), 2);
    assert!(!rig.last().rewritten);
    assert!(!rig.app.engines.asked.last().unwrap().rewrite.enabled);
    rig.desk().now = retry;
    assert_eq!(rig.app.rewrite_retry_at_ms(), None);
    rig.dictate();
    assert!(rig.last().rewritten);
}

#[test]
fn a_command_still_asks_the_language_model_while_it_is_rested() {
    let raw = "please send the report to the team tomorrow";
    let mut rig = rig(&[raw, raw, "make it formal"]);
    rig.set(|settings| settings.rewrite.enabled = true);
    rig.app.engines.llm = Some(Scripted::new(vec![
        Err("timeout".into()),
        Err("timeout".into()),
        Ok("Formally.".into()),
    ]));
    rig.dictate();
    rig.dictate();
    assert!(rig.app.rewrite_retry_at_ms().is_some());
    rig.press(Bind::Command);
    rig.wait(1500);
    rig.release(Bind::Command);
    assert_eq!(rig.pasted().last().unwrap(), "Formally.");
}

#[test]
fn changing_the_language_model_settings_ends_its_rest() {
    let raw = "please send the report to the team tomorrow";
    let mut rig = rig(&[raw, raw, raw]);
    rig.set(|settings| settings.rewrite.enabled = true);
    rig.app.engines.llm = Some(Scripted::new(vec![
        Err("timeout".into()),
        Err("timeout".into()),
        Ok("Please send the report to the team tomorrow.".into()),
    ]));
    rig.dictate();
    rig.dictate();
    assert!(rig.app.rewrite_retry_at_ms().is_some());
    rig.set(|settings| settings.rewrite.model = "replacement model".into());
    rig.dictate();
    assert!(rig.last().rewritten);
    assert_eq!(rig.app.rewrite_retry_at_ms(), None);
}

#[test]
fn history_that_cannot_be_saved_still_delivers_the_text() {
    for pasted in [true, false] {
        let mut rig = rig(&["please save these dictated words"]);
        let db = rusqlite::Connection::open(rig.library.database()).unwrap();
        db.execute_batch(
            "CREATE TRIGGER fail_insert BEFORE INSERT ON dictations BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
        if !pasted {
            rig.desk().focus = Focus::NotEditable;
        }
        rig.dictate();
        assert!(rig.history().is_empty());
        let (name, _) = rig.desk().saved[0].clone();
        assert!(rig.log().contains(&format!("delete:{name}")));
        if pasted {
            assert_eq!(
                rig.last_bar(),
                notice("Text pasted, but history could not be saved: disk full", true, false)
            );
        } else {
            assert_eq!(
                rig.last_bar(),
                card(
                    "Please save these dictated words.",
                    "History could not be saved: disk full. Copy your text here."
                )
            );
        }
    }
}
