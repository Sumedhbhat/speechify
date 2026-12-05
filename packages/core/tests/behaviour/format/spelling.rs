use speechify_core::format::spelling::*;
use speechify_core::format::Edits;
use speechify_core::settings::Spelling;

fn run(text: &str) -> String {
    apply(text, Spelling::Indian, &mut Edits::default())
}

#[test]
fn converts_common_families() {
    assert_eq!(run("My favorite color is gray."), "My favourite colour is grey.");
    assert_eq!(
        run("Please organize and prioritize the organization's work."),
        "Please organise and prioritise the organisation's work."
    );
    assert_eq!(
        run("We analyzed it while traveling to the center."),
        "We analysed it while travelling to the centre."
    );
}

#[test]
fn keeps_case() {
    assert_eq!(run("Color COLOR color"), "Colour COLOUR colour");
    assert_eq!(run("Realize it"), "Realise it");
}

#[test]
fn leaves_other_words_and_american_users_alone() {
    assert_eq!(
        run("The size of the prize, a program and a colorado trip."),
        "The size of the prize, a program and a colorado trip."
    );
    let mut edits = Edits::default();
    assert_eq!(apply("color", Spelling::American, &mut edits), "color");
    apply("color and program", Spelling::Indian, &mut edits);
    assert_eq!(edits.spellings, 1);
}
