mod copy_last;
mod deliver;
mod discard;
mod feedback;
mod listen;
mod mode;
mod notice;
mod paste_last;
mod process;
mod remember;
mod retry;
mod review;
mod start;
mod stop;

use crate::fakes::{library, listening, rig, rig_on, Fake, Models};
use speechify_application::dictation::Event;
use speechify_application::shortcuts::Bind;

#[test]
fn the_library_plans_the_first_run_then_builds_the_controller() {
    let library = library("first-run");
    let probes = std::cell::Cell::new(0);
    let probe = || {
        probes.set(probes.get() + 1);
        Vec::new()
    };
    let first = library
        .controller(Fake::default(), Models::hearing(&[]), probe)
        .unwrap();
    assert!(!first.settings().rewrite.enabled, "no graphics card: rules only");
    assert_eq!(first.settings().rewrite.url, "http://127.0.0.1:11434");
    assert_eq!(first.settings().rewrite.model, "qwen3:1.7b");
    assert!(crate::fakes::store(&library).get("first_run_plan").is_some());

    crate::fakes::save(&library, |settings| settings.sounds = false);
    let again = library
        .controller(Fake::default(), Models::hearing(&[]), probe)
        .unwrap();
    assert!(!again.settings().sounds);
    assert_eq!(probes.get(), 1, "only the first start probes devices");
}

#[cfg(not(windows))]
#[test]
fn a_library_whose_folder_is_gone_cannot_build_a_controller() {
    let library = library("controller-gone");
    std::fs::remove_dir_all(library.data_dir()).unwrap();
    assert!(library
        .controller(Fake::default(), Models::hearing(&[]), Vec::new)
        .is_err());
}

#[test]
fn the_controller_reads_settings_saved_since_it_was_built() {
    let rig = rig(&[]);
    assert!(rig.app.settings().sounds);
    rig.set(|settings| settings.sounds = false);
    assert!(!rig.app.settings().sounds);
}

#[test]
fn the_controller_is_idle_only_when_neither_recording_nor_processing() {
    let mut rig = rig(&["hello there"]);
    assert!(rig.app.is_idle());
    rig.press(Bind::PushToTalk);
    assert!(!rig.app.is_idle());
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    assert!(rig.app.is_idle());
}

#[test]
fn a_tap_is_timed_from_its_keys_not_from_when_it_was_handled() {
    let mut rig = rig(&[]);
    rig.press(Bind::PushToTalk);
    rig.wait(700);
    rig.app.handle_with_input_age(Event::Up(Bind::PushToTalk), 600);
    assert_eq!(rig.log(), ["start:"]);
    rig.app.handle_with_input_age(Event::Down(Bind::PushToTalk), 450);
    assert_eq!(rig.log(), ["start:", "chime:Start"]);
    assert_eq!(rig.bars(), [listening(false, true)]);
}

#[test]
fn a_controller_built_over_an_existing_library_keeps_its_history() {
    let library = library("controller-reopen");
    let mut first = rig_on(library, &["kept across restarts"]);
    first.dictate();
    let second = rig_on(first.library, &[]);
    assert_eq!(second.last().text, "Kept across restarts.");
}
