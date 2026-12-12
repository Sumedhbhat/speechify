use super::run;
use speechify_core::pipeline::text::steps::fillers::STEP;
use speechify_core::settings::Settings;

#[test]
fn hesitations_are_removed_and_each_counts_as_a_fix() {
    let (text, context) = run(&STEP, Settings::default(), "Um, I think, uh, we should go.");
    assert_eq!(text, "I think, we should go.");
    assert_eq!((context.edits.fillers, context.edits.total()), (2, 2));
}

#[test]
fn words_without_hesitations_are_left_alone() {
    let (text, context) = run(&STEP, Settings::default(), "I think we should go.");
    assert_eq!(text, "I think we should go.");
    assert_eq!(context.edits.total(), 0);
}
