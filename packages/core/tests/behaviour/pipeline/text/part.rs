use super::steps::services;
use super::{A, DISCARD};
use speechify_core::context::{Category, Target};
use speechify_core::pipeline::text::{clean_part, dictation_steps, Composed, Part, TextStepFactory, Where};
use speechify_core::settings::Settings;
use speechify_core::store::{Clock, Store};

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn at(target: &Target, category: Category, record_steps: bool) -> Where<'_> {
    Where {
        part: Part::Dictation,
        before: "",
        target,
        category,
        record_steps,
    }
}

fn clean(raw: &str, settings: Settings, factories: &[&'static TextStepFactory]) -> Option<Composed> {
    let store = Store::memory();
    let target = Target::default();
    clean_part(
        raw,
        &at(&target, Category::Other, false),
        factories,
        &services(settings, &store),
    )
    .composed
}

#[test]
fn a_part_is_heard_trimmed_and_composed_with_its_fixes() {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    let target = Target::default();
    let cleaned = clean_part(
        "  um tell sumit the color is fine  ",
        &at(&target, Category::Other, false),
        dictation_steps(),
        &services(Settings::default(), &store),
    );
    let composed = cleaned.composed.unwrap();
    assert_eq!(composed.text, "Tell Sumedh the colour is fine.");
    assert_eq!(composed.fixes, 3);
    assert!(!composed.rewritten && !composed.press_enter && composed.fallback.is_none());
    assert_eq!(cleaned.spoken, "um tell sumit the color is fine");
    assert_eq!(cleaned.fired, [0]);
    assert!(cleaned.steps.is_empty() && cleaned.asked.is_none() && cleaned.answered.is_none());
}

#[test]
fn a_part_records_every_step_that_ran_when_asked() {
    let store = Store::memory();
    let target = Target::default();
    let cleaned = clean_part(
        "um hello there friend",
        &at(&target, Category::Other, true),
        dictation_steps(),
        &services(Settings::default(), &store),
    );
    let ran: Vec<&str> = cleaned.steps.iter().map(|run| run.step).collect();
    let part: Vec<&str> = dictation_steps()
        .iter()
        .filter(|step| step.name != "joined_style")
        .map(|step| step.name)
        .collect();
    assert_eq!(ran, part);
    let changed: Vec<&str> = cleaned
        .steps
        .iter()
        .filter(|run| run.changed)
        .map(|run| run.step)
        .collect();
    assert_eq!(changed, ["fillers", "style"]);
}

#[test]
fn a_part_that_comes_to_nothing_is_dropped_unless_it_presses_enter() {
    assert_eq!(clean("um", Settings::default(), dictation_steps()), None);
    assert_eq!(clean("   ", Settings::default(), dictation_steps()), None);
    assert_eq!(clean("hello", Settings::default(), &[&A, &DISCARD]), None);
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let enter = clean("press enter", settings, dictation_steps()).unwrap();
    assert_eq!((enter.text.as_str(), enter.press_enter), ("", true));
}

#[test]
fn a_literal_destination_keeps_the_words_as_heard() {
    let store = Store::memory();
    let target = Target::default();
    let cleaned = clean_part(
        "git status um",
        &at(&target, Category::Terminal, false),
        dictation_steps(),
        &services(Settings::default(), &store),
    );
    let composed = cleaned.composed.unwrap();
    assert_eq!((composed.text.as_str(), composed.fixes), ("git status um", 0));
}
