use super::{A, B, KEEP, WHOLE};
use speechify_core::pipeline::teacher::teacher_steps;
use speechify_core::pipeline::text::steps::*;
use speechify_core::pipeline::text::{dictation_steps, sorted, Scope, TextStepFactory};

fn names(factories: &[&'static TextStepFactory]) -> Vec<&'static str> {
    factories.iter().map(|factory| factory.name).collect()
}

fn every_step() -> Vec<&'static TextStepFactory> {
    vec![
        &backtrack::STEP,
        &collapse::STEP,
        &fillers::STEP,
        &joined_style::STEP,
        &language_model::STEP,
        &lists::STEP,
        &numbers::STEP,
        &press_enter::STEP,
        &regroup::STEP,
        &replacements::STEP,
        &restart::STEP,
        &spelling::STEP,
        &spoken::STEP,
        &style::STEP,
        &tidy::STEP,
    ]
}

#[test]
fn steps_are_ordered_by_priority_then_name() {
    assert_eq!(
        names(&sorted([&A, &WHOLE, &KEEP, &B].into_iter())),
        ["whole", "b", "keep", "a"]
    );
}

#[test]
fn a_dictation_runs_every_text_step_in_priority_order() {
    assert_eq!(
        names(dictation_steps()),
        [
            "press_enter",
            "restart",
            "collapse",
            "fillers",
            "backtrack",
            "spoken",
            "numbers",
            "lists",
            "language_model",
            "regroup",
            "spelling",
            "replacements",
            "tidy",
            "style",
            "joined_style",
        ]
    );
    let priorities: Vec<u16> = dictation_steps().iter().map(|step| step.priority).collect();
    assert!(priorities.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(names(&sorted(every_step().into_iter())), names(dictation_steps()));
}

#[test]
fn only_joining_blocks_runs_on_the_whole_dictation() {
    let whole: Vec<_> = dictation_steps()
        .iter()
        .filter(|step| step.scope == Scope::Whole)
        .collect();
    assert_eq!(whole.len(), 1);
    assert_eq!(whole[0].name, "joined_style");
}

#[test]
fn the_teacher_runs_every_part_step_but_never_joins_blocks() {
    let part: Vec<&str> = names(dictation_steps())
        .into_iter()
        .filter(|name| *name != "joined_style")
        .collect();
    assert_eq!(names(teacher_steps()), part);
}
