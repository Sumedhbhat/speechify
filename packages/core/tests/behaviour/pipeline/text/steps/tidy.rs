use super::run;
use speechify_core::pipeline::text::CleanStep;
use speechify_core::settings::Settings;

#[test]
fn punctuation_and_sentence_starts_are_tidied_without_counting_as_fixes() {
    let (text, context) = run(CleanStep::Tidy, Settings::default(), "hello , world . how are you");
    assert_eq!(text, "Hello, world. How are you");
    assert_eq!(context.edits.total(), 0);
}

#[test]
fn tidy_text_is_left_alone() {
    let (text, _) = run(CleanStep::Tidy, Settings::default(), "Hello, world.");
    assert_eq!(text, "Hello, world.");
}
