use super::run;
use speechify_core::pipeline::text::CleanStep;
use speechify_core::settings::{Settings, Spelling};

fn spelled(spelling: Spelling) -> Settings {
    Settings {
        spelling,
        ..Settings::default()
    }
}

#[test]
fn american_spellings_become_the_users_and_each_counts_as_a_fix() {
    let (text, context) = run(
        CleanStep::Spelling,
        spelled(Spelling::Indian),
        "the color of the organization",
    );
    assert_eq!(text, "the colour of the organisation");
    assert_eq!((context.edits.spellings, context.edits.total()), (2, 2));
}

#[test]
fn american_users_keep_american_spelling() {
    let (text, context) = run(
        CleanStep::Spelling,
        spelled(Spelling::American),
        "the color of the organization",
    );
    assert_eq!(text, "the color of the organization");
    assert_eq!(context.edits.total(), 0);
}
