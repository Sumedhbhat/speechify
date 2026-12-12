use crate::fakes::{library, Fake, Models};
use speechify_application::services::{
    AudioFiles, Clipboard, FocusedApp, Microphone, Overlay, Paster, Platform, Sounds, Time,
};

fn is_platform<P: Platform>(_: &P) -> bool {
    true
}

fn uses_each_service<P: Microphone + FocusedApp + Paster + Clipboard + Sounds + Overlay + AudioFiles + Time>(
    platform: &P,
) -> bool {
    is_platform(platform)
}

#[test]
fn anything_that_provides_every_service_is_a_platform() {
    assert!(uses_each_service(&Fake::default()));
}

#[test]
fn a_platform_and_engines_are_all_a_controller_needs() {
    let controller = library("platform")
        .controller(Fake::default(), Models::hearing(&[]), Vec::new)
        .unwrap();
    assert!(controller.is_idle());
}
