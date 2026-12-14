use super::run;
use speechify_core::pipeline::text::steps::COLLAPSE;
use speechify_core::settings::Settings;

#[test]
fn runs_of_spaces_collapse_but_line_breaks_stay() {
    let (text, context) = run(&COLLAPSE, Settings::default(), "  hello   there \n  you  ");
    assert_eq!(text, "hello there\nyou");
    assert_eq!(context.edits.total(), 0);
}

#[test]
fn tidy_spacing_is_left_alone() {
    let (text, _) = run(&COLLAPSE, Settings::default(), "hello there");
    assert_eq!(text, "hello there");
}
