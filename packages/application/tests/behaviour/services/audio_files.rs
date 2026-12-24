use crate::fakes::{rig, EPOCH};
use speechify_core::asr::Fixed;
use speechify_core::settings::Retention;

#[test]
fn a_kept_recording_is_named_by_when_it_was_made() {
    let mut rig = rig(&["keep this"]);
    rig.wait(5000);
    rig.dictate();
    let (name, samples) = rig.desk().saved[0].clone();
    assert_eq!(name, format!("{}-7000.flac", EPOCH + 7));
    assert_eq!(samples, 32_000);
}

#[test]
fn the_nightly_review_loads_the_kept_recordings() {
    let mut rig = rig(&["review this"]);
    rig.dictate();
    let name = rig.last().audio;
    rig.app.engines.teacher_asr = Fixed::new(&["Review this."]);
    rig.app.review_if_due(true, &|| true).unwrap().unwrap();
    assert!(rig.log().contains(&format!("load:{name}")));
}

#[test]
fn recordings_are_deleted_with_their_dictations() {
    let mut rig = rig(&["delete this"]);
    rig.dictate();
    let name = rig.last().audio;
    rig.set(|settings| settings.retention = Retention::Never);
    rig.app.apply_retention();
    assert_eq!(rig.last_log(), format!("delete:{name}"));
}
