use super::steps::services;
use super::PART_STEPS;
use crate::trace::traced;
use speechify_core::context::{Category, Target};
use speechify_core::pipeline::text::{CleanStep, Cleaner, Composed, Part, TextContext};
use speechify_core::pipeline::DICTATION_CLEANER;
use speechify_core::settings::Settings;
use speechify_core::store::{Clock, Store};

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn at(category: Category) -> TextContext {
    TextContext::new(Part::Dictation, "", &Target::default(), category)
}

fn clean(raw: &str, settings: Settings) -> Option<Composed> {
    DICTATION_CLEANER
        .clean(raw, at(Category::Other), &services(settings, &Store::memory()))
        .composed
}

#[test]
fn a_part_is_heard_trimmed_and_composed_with_its_fixes() {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    let cleaned = DICTATION_CLEANER.clean(
        "  um tell sumit the color is fine  ",
        at(Category::Other),
        &services(Settings::default(), &store),
    );
    let composed = cleaned.composed.unwrap();
    assert_eq!(composed.text, "Tell Sumedh the colour is fine.");
    assert_eq!(composed.fixes, 3);
    assert!(!composed.rewritten && !composed.press_enter && composed.fallback.is_none());
    assert_eq!(cleaned.fired, [0]);
    assert!(cleaned.answered.is_none());
}

#[test]
fn a_part_records_every_step_that_ran_when_asked() {
    let store = Store::memory();
    let (_, trace) = traced(|| {
        DICTATION_CLEANER.clean(
            "um hello there friend",
            at(Category::Other),
            &services(Settings::default(), &store),
        )
    });
    let steps = trace.steps();
    let ran: Vec<&str> = steps.iter().map(|run| run.step.as_str()).collect();
    assert_eq!(ran, PART_STEPS);
    assert!(steps.windows(2).all(|pair| pair[0].at_ms <= pair[1].at_ms));
    assert!(steps
        .iter()
        .filter(|step| !step.changed)
        .all(|step| step.before.is_empty() && step.after.is_empty()));
    let changed: Vec<&str> = steps
        .iter()
        .filter(|run| run.changed)
        .map(|run| run.step.as_str())
        .collect();
    assert_eq!(changed, ["fillers", "style"]);
}

#[test]
fn a_part_that_comes_to_nothing_is_dropped_unless_it_presses_enter() {
    assert_eq!(clean("um", Settings::default()), None);
    assert_eq!(clean("   ", Settings::default()), None);
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let enter = clean("press enter", settings).unwrap();
    assert_eq!((enter.text.as_str(), enter.press_enter), ("", true));
}

#[test]
fn a_literal_destination_keeps_the_words_as_heard() {
    let store = Store::memory();
    let cleaned = DICTATION_CLEANER.clean(
        "git status um",
        at(Category::Terminal),
        &services(Settings::default(), &store),
    );
    let composed = cleaned.composed.unwrap();
    assert_eq!((composed.text.as_str(), composed.fixes), ("git status um", 0));
}

#[test]
fn cleanup_stops_when_there_is_nothing_left_to_say() {
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let (_, trace) = traced(|| clean("press enter", settings));
    assert_eq!(trace.steps().len(), 1);
    assert_eq!(trace.steps()[0].step, "press_enter");
    let (_, trace) = traced(|| clean("   ", Settings::default()));
    assert!(trace.steps().is_empty());
}

#[test]
fn an_empty_model_answer_stops_before_final_formatting() {
    let mut services = services(Settings::default(), &Store::memory());
    let model = speechify_core::llm::Scripted::new(vec![Ok("EMPTY".into())]);
    services.rewriter = Some(&model);
    let (cleaned, trace) =
        traced(|| DICTATION_CLEANER.clean("um uh um uh um uh um uh um uh", at(Category::Other), &services));
    assert!(cleaned.composed.is_none());
    assert_eq!(trace.steps().last().unwrap().step, "language_model");
}

#[test]
fn cleanup_orders_the_selected_steps_by_priority_and_runs_each_once() {
    use CleanStep::*;
    assert_eq!(Restart.priority(), PressEnter.priority() + 100);
    assert_eq!(Collapse.priority(), Restart.priority() + 100);
    let cleaner = Cleaner::new([Style, Collapse, PressEnter, Spelling, Collapse]);
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let services = services(settings, &Store::memory());
    let (cleaned, trace) = traced(|| cleaner.clean("the  color is fine press enter", at(Category::Other), &services));
    let steps = trace.steps();
    assert_eq!(
        steps.iter().map(|step| step.step.as_str()).collect::<Vec<_>>(),
        ["press_enter", "collapse", "spelling", "style"]
    );
    let composed = cleaned.composed.unwrap();
    assert!(composed.press_enter);
    assert_eq!(composed.text, "the colour is fine.");
}
