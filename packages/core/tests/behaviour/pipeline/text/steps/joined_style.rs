use super::run_in;
use speechify_core::context::Category;
use speechify_core::pipeline::text::steps::joined_style::STEP;
use speechify_core::pipeline::text::{Part, Scope};
use speechify_core::settings::Settings;

fn join(category: Category, joined: &str) -> String {
    run_in(&STEP, Settings::default(), Part::Dictation, category, joined).0
}

#[test]
fn joined_blocks_take_the_categorys_style_once() {
    assert_eq!(STEP.scope, Scope::Whole);
    assert_eq!(
        join(Category::Personal, "First part. Then the rest."),
        "First part. Then the rest"
    );
    assert_eq!(
        join(Category::Work, "First part. Then the rest"),
        "First part. Then the rest."
    );
}

#[test]
fn joined_blocks_in_literal_destinations_are_left_as_typed() {
    for category in [Category::Code, Category::Terminal] {
        assert_eq!(join(category, "git status and git log"), "git status and git log");
    }
}
