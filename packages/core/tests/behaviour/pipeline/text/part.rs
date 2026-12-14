use super::steps::services;
use super::PART_STEPS;
use crate::trace::traced;
use speechify_core::context::{Category, Target};
use speechify_core::pipeline::text::{clean_part, Composed, Part, TextContext};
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
    clean_part(raw, at(Category::Other), &services(settings, &Store::memory())).composed
}

#[test]
fn a_part_is_heard_trimmed_and_composed_with_its_fixes() {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    let cleaned = clean_part(
        "  um tell sumit the color is fine  ",
        at(Category::Other),
        &services(Settings::default(), &store),
    );
    let composed = cleaned.composed.unwrap();
    assert_eq!(composed.text, "Tell Sumedh the colour is fine.");
    assert_eq!(composed.fixes, 3);
    assert!(!composed.rewritten && !composed.press_enter && composed.fallback.is_none());
    assert_eq!(cleaned.spoken, "um tell sumit the color is fine");
    assert_eq!(cleaned.fired, [0]);
    assert!(cleaned.answered.is_none());
}

#[test]
fn a_part_records_every_step_that_ran_when_asked() {
    let store = Store::memory();
    let (_, trace) = traced(|| {
        clean_part(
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
    let cleaned = clean_part(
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
    let (cleaned, trace) = traced(|| clean_part("um uh um uh um uh um uh um uh", at(Category::Other), &services));
    assert!(cleaned.composed.is_none());
    assert_eq!(trace.steps().last().unwrap().step, "language_model");
}
