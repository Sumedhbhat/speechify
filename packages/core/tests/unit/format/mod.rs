use super::*;

fn run(raw: &str) -> String {
    let options = Options {
        style: Style::Formal,
        spelling: Spelling::Indian,
        numbers: NumberSystem::Indian,
        replacements: &[],
        literal: false,
    };
    format(raw, &options).text
}

#[test]
fn spoken_enumeration_becomes_a_numbered_list() {
    assert_eq!(
        run("um my plan for today is one, buy milk. two, call mom. three, pay the bills"),
        "My plan for today is:\n1. Buy milk\n2. Call mom\n3. Pay the bills"
    );
}

#[test]
fn corrections_numbers_and_spelling_combine() {
    assert_eq!(
        run("the color budget is two lakh fifty thousand rupees, actually three lakh rupees"),
        "The colour budget is ₹3 lakh."
    );
}

#[test]
fn literal_targets_keep_wording_but_still_get_the_dictionary() {
    let replacements = [Replacement::new("get hub", "GitHub")];
    let options = Options {
        style: Style::VeryCasual,
        spelling: Spelling::Indian,
        numbers: NumberSystem::Indian,
        replacements: &replacements,
        literal: true,
    };
    let out = format("Push the color fix to get hub.", &options);
    assert_eq!(out.text, "Push the color fix to GitHub.");
    assert_eq!(out.fired, vec![0]);
    assert_eq!(out.edits.total(), 1);
}

#[test]
fn literal_commands_keep_case_numbers_spacing_and_identifiers() {
    let replacements = [Replacement::new("get hub", "GitHub")];
    let options = Options {
        style: Style::Formal,
        spelling: Spelling::Indian,
        numbers: NumberSystem::Indian,
        replacements: &replacements,
        literal: true,
    };
    let raw = "git status; printf '1,234'\n  color = get hub";
    for result in [format(raw, &options), finish(raw, &options, Edits::default())] {
        assert_eq!(result.text, "git status; printf '1,234'\n  color = GitHub");
        assert_eq!(result.fired, vec![0]);
        assert_eq!(result.edits.total(), 1);
    }
}
