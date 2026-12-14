use super::run;
use speechify_core::pipeline::text::CleanStep;
use speechify_core::settings::Settings;

#[test]
fn a_restarted_phrase_keeps_only_the_second_try_and_counts_as_a_fix() {
    let said = "let's merge the latest branch, latest master branch into this branch, please";
    let meant = "let's merge the latest master branch into this branch, please";
    let (text, context) = run(CleanStep::Restart, Settings::default(), said);
    assert_eq!(text, meant);
    assert_eq!((context.edits.backtracks, context.edits.total()), (1, 1));
}

#[test]
fn the_repaired_words_are_what_the_model_is_given() {
    let (text, context) = run(
        CleanStep::Restart,
        Settings::default(),
        "Run the tests, run the unit tests.",
    );
    assert_eq!(text, "Run the unit tests.");
    assert_eq!(context.spoken, "Run the unit tests.");
}

#[test]
fn a_dictation_without_a_restart_is_left_alone() {
    let said = "we should run the tests before we push";
    let (text, context) = run(CleanStep::Restart, Settings::default(), said);
    assert_eq!((text.as_str(), context.spoken.as_str()), (said, said));
    assert_eq!(context.edits.total(), 0);
}
