mod backtrack;
mod collapse;
mod fillers;
mod joined_style;
mod language_model;
mod lists;
mod numbers;
mod press_enter;
mod regroup;
mod replacements;
mod restart;
mod spelling;
mod spoken;
mod style;
mod tidy;

use speechify_core::context::{Category, Target};
use speechify_core::pipeline::text::steps;
use speechify_core::pipeline::text::{Part, TextContext, TextStepFactory};
use speechify_core::services::{Services, Vocabulary};
use speechify_core::settings::{Cleanup, Settings};
use speechify_core::store::Store;
use std::sync::Arc;

pub fn services(settings: Settings, store: &Store) -> Services<'static> {
    Services {
        settings: Arc::new(settings),
        vocabulary: Arc::new(Vocabulary::read(store, Category::Other, true)),
        language_model: None,
    }
}

pub fn heard(part: Part, category: Category, said: &str) -> TextContext {
    let mut context = TextContext::new(part, "", &Target::default(), category);
    context.hear(said);
    context
}

pub fn apply(step: &TextStepFactory, services: &Services, context: &mut TextContext) -> String {
    let said = context.spoken.clone();
    (step.build)(services).apply(said, context)
}

pub fn run_in(
    step: &TextStepFactory,
    settings: Settings,
    part: Part,
    category: Category,
    said: &str,
) -> (String, TextContext) {
    let mut context = heard(part, category, said);
    let text = apply(step, &services(settings, &Store::memory()), &mut context);
    (text, context)
}

pub fn run(step: &TextStepFactory, settings: Settings, said: &str) -> (String, TextContext) {
    run_in(step, settings, Part::Dictation, Category::Other, said)
}

pub fn raw_mode() -> Settings {
    let mut settings = Settings::default();
    settings.rewrite.level = Cleanup::None;
    settings
}

fn formatting() -> Vec<(&'static TextStepFactory, &'static str)> {
    vec![
        (&steps::restart::STEP, "Run the tests, run the unit tests."),
        (&steps::collapse::STEP, "two  spaces"),
        (&steps::fillers::STEP, "um we should go"),
        (&steps::backtrack::STEP, "Meet on Monday. No wait, Tuesday."),
        (&steps::spoken::STEP, "milk new line eggs"),
        (&steps::numbers::STEP, "I need twenty five copies"),
        (&steps::lists::STEP, "one buy milk two call mom three pay bills"),
        (&steps::regroup::STEP, "It cost 250,000."),
        (&steps::spelling::STEP, "the color is fine"),
        (&steps::tidy::STEP, "hello , world"),
        (&steps::style::STEP, "See you at the office"),
    ]
}

#[test]
fn every_formatting_step_changes_ordinary_dictation() {
    for (step, said) in formatting() {
        let (text, _) = run(step, Settings::default(), said);
        assert_ne!(text, said, "{}", step.name);
    }
}

#[test]
fn formatting_steps_type_literal_destinations_as_heard() {
    for (step, said) in formatting() {
        for category in [Category::Code, Category::Terminal] {
            let (text, context) = run_in(step, Settings::default(), Part::Dictation, category, said);
            assert_eq!(text, said, "{} in {category:?}", step.name);
            assert_eq!(context.edits.total(), 0, "{}", step.name);
            assert_eq!(context.spoken, said, "{}", step.name);
        }
    }
}

#[test]
fn formatting_steps_step_aside_in_raw_mode_unless_the_model_already_rewrote() {
    for (step, said) in formatting() {
        let (text, context) = run(step, raw_mode(), said);
        assert_eq!(text, said, "{}", step.name);
        assert_eq!(context.edits.total(), 0, "{}", step.name);
        let mut rewritten = heard(Part::Dictation, Category::Other, said);
        rewritten.rewritten = true;
        let text = apply(step, &services(raw_mode(), &Store::memory()), &mut rewritten);
        assert_ne!(text, said, "{}", step.name);
    }
}

#[test]
fn formatting_steps_run_on_blocks_as_well_as_whole_dictations() {
    for (step, said) in formatting() {
        let block = Part::Block { said: 40, last: false };
        let (text, _) = run_in(step, Settings::default(), block, Category::Other, said);
        assert_ne!(text, said, "{}", step.name);
    }
}
