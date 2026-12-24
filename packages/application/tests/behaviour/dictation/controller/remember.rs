use crate::fakes::rig;
use speechify_core::settings::Retention;
use speechify_core::store::{Attempt, Dictation};

fn old_dictation() -> Dictation {
    Dictation {
        audio: "old.wav".into(),
        created_at: 1_700_000_000,
        text: "old".into(),
        ..Dictation::default()
    }
}

#[test]
fn the_recording_is_kept_with_the_dictation() {
    let mut rig = rig(&["keep my voice"]);
    rig.dictate();
    let saved = rig.desk().saved.clone();
    assert_eq!(saved.len(), 1);
    assert!(saved[0].0.ends_with(".flac"));
    assert_eq!(saved[0].1, 32_000);
    assert_eq!(rig.last().audio, saved[0].0);
}

#[test]
fn no_recording_is_kept_when_audio_is_not_wanted() {
    let mut rig = rig(&["forget my voice"]);
    rig.set(|settings| settings.keep_audio = false);
    rig.dictate();
    assert!(rig.desk().saved.is_empty());
    assert_eq!(rig.last().audio, "");
}

#[test]
fn a_recording_that_cannot_be_written_leaves_the_dictation_without_audio() {
    let mut rig = rig(&["more words"]);
    rig.desk().save_fails = true;
    rig.dictate();
    assert_eq!(rig.last().audio, "");
    assert_eq!(rig.last().text, "More words");
}

#[test]
fn a_new_dictation_removes_expired_history_and_recordings() {
    let mut rig = rig(&["fresh words today"]);
    rig.store().add_dictation(&old_dictation()).unwrap();
    rig.store()
        .add_attempt(&Attempt {
            created_at: 1_700_000_000,
            ..Attempt::default()
        })
        .unwrap();
    rig.set(|settings| settings.retention = Retention::Day);
    rig.dictate();
    assert!(rig.log().contains(&"delete:old.wav".to_string()));
    assert_eq!(rig.history().len(), 1);
    assert!(rig.attempts().is_empty());
}

#[test]
fn with_history_off_nothing_is_kept_and_what_was_kept_is_removed() {
    let mut rig = rig(&["previous recording", "private recording"]);
    rig.dictate();
    let audio = rig.last().audio;
    rig.set(|settings| settings.retention = Retention::Never);
    rig.dictate();
    assert!(rig.history().is_empty());
    assert!(rig.log().contains(&format!("delete:{audio}")));
    assert_eq!(rig.desk().saved.len(), 1);
    rig.desk().audio = vec![0.0; 32_000];
    rig.dictate();
    assert!(rig.attempts().is_empty());
}

#[test]
fn retention_applies_without_waiting_for_a_dictation() {
    let mut rig = rig(&[]);
    rig.store().add_dictation(&old_dictation()).unwrap();
    assert!(!rig.app.apply_retention());
    assert_eq!(rig.history().len(), 1);
    rig.set(|settings| settings.retention = Retention::Day);
    assert!(rig.app.apply_retention());
    assert!(rig.history().is_empty());
    assert!(!rig.app.apply_retention());
    assert!(rig.log().contains(&"delete:old.wav".to_string()));
}

#[test]
fn retention_on_its_own_also_clears_old_attempts() {
    let mut rig = rig(&[]);
    rig.store()
        .add_attempt(&Attempt {
            created_at: 1_700_000_000,
            ..Attempt::default()
        })
        .unwrap();
    rig.set(|settings| settings.retention = Retention::Day);
    assert!(!rig.app.apply_retention());
    assert!(rig.attempts().is_empty());
}
