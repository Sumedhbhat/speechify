use super::run;
use speechify_core::pipeline::text::CleanStep;
use speechify_core::settings::Settings;

#[test]
fn spoken_line_commands_become_breaks_without_counting_as_fixes() {
    let (text, context) = run(
        CleanStep::Spoken,
        Settings::default(),
        "Hi Asha, new line. Thanks for the notes",
    );
    assert_eq!(text, "Hi Asha\nThanks for the notes");
    assert_eq!(context.edits.total(), 0);
}

#[test]
fn layout_words_in_a_sentence_are_left_alone() {
    let said = "We launched a new line of products.";
    let (text, _) = run(CleanStep::Spoken, Settings::default(), said);
    assert_eq!(text, said);
}
