use super::run;
use speechify_core::pipeline::text::CleanStep;
use speechify_core::settings::{NumberSystem, Settings};

fn counting(numbers: NumberSystem) -> Settings {
    Settings {
        numbers,
        ..Settings::default()
    }
}

#[test]
fn written_numbers_are_regrouped_for_the_chosen_system_without_counting_as_fixes() {
    let (text, context) = run(
        CleanStep::Regroup,
        counting(NumberSystem::Indian),
        "It cost 250,000 and 1,200.",
    );
    assert_eq!(text, "It cost 2,50,000 and 1200.");
    assert_eq!(context.edits.total(), 0);
    let (text, _) = run(
        CleanStep::Regroup,
        counting(NumberSystem::International),
        "It cost 2,50,000.",
    );
    assert_eq!(text, "It cost 250,000.");
}

#[test]
fn numbers_already_grouped_for_the_system_are_left_alone() {
    let (text, _) = run(CleanStep::Regroup, counting(NumberSystem::Indian), "It cost 2,50,000.");
    assert_eq!(text, "It cost 2,50,000.");
}
