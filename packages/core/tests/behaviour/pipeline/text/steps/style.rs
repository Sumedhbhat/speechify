use super::run_in;
use speechify_core::context::Category;
use speechify_core::pipeline::text::{CleanStep, Part};
use speechify_core::settings::{Settings, Style};

#[test]
fn a_dictation_takes_its_categorys_style() {
    let said = "On my way. See you soon.";
    let (text, _) = run_in(
        CleanStep::Style,
        Settings::default(),
        Part::Dictation,
        Category::Personal,
        said,
    );
    assert_eq!(text, "On my way. See you soon");
    let (text, _) = run_in(
        CleanStep::Style,
        Settings::default(),
        Part::Dictation,
        Category::Work,
        said,
    );
    assert_eq!(text, said);
    let mut settings = Settings::default();
    settings.styles.work = Style::Excited;
    let (text, _) = run_in(CleanStep::Style, settings, Part::Dictation, Category::Work, said);
    assert_eq!(text, "On my way. See you soon!");
}

#[test]
fn a_block_is_written_formally_until_the_blocks_are_joined() {
    let block = Part::Block { said: 40, last: true };
    let (text, context) = run_in(
        CleanStep::Style,
        Settings::default(),
        block,
        Category::Personal,
        "See you at the office",
    );
    assert_eq!(text, "See you at the office.");
    assert_eq!(context.edits.total(), 0);
}
