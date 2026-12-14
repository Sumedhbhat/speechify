use super::run;
use speechify_core::pipeline::text::CleanStep;
use speechify_core::settings::Settings;

#[test]
fn a_spoken_correction_replaces_what_it_corrects() {
    let (text, context) = run(
        CleanStep::Backtrack,
        Settings::default(),
        "Meet on Monday. No wait, Tuesday.",
    );
    assert_eq!(text, "Meet on Tuesday.");
    assert_eq!((context.edits.backtracks, context.edits.total()), (1, 1));
}

#[test]
fn ordinary_uses_of_correction_words_are_left_alone() {
    let said = "We should actually ship it on Friday.";
    let (text, context) = run(CleanStep::Backtrack, Settings::default(), said);
    assert_eq!(text, said);
    assert_eq!(context.edits.total(), 0);
}
