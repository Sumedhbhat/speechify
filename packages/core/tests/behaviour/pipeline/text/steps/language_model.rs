use super::{heard, raw_mode};
use crate::trace::traced;
use speechify_core::context::{Category, Target};
use speechify_core::llm::Scripted;
use speechify_core::pipeline::text::steps::language_model::STEP;
use speechify_core::pipeline::text::{Part, TextContext};
use speechify_core::services::{LanguageModel, Services, Vocabulary};
use speechify_core::settings::Settings;
use speechify_core::store::{Clock, Store};
use speechify_core::trace::{Span, Stage};
use std::sync::Arc;

const SAID: &str = "so the plan is to ship it on thursday morning";

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn ask(settings: Settings, llm: &Scripted, cooling: bool, context: &mut TextContext) -> String {
    ask_traced(settings, llm, cooling, context).0
}

fn ask_traced(settings: Settings, llm: &Scripted, cooling: bool, context: &mut TextContext) -> (String, Vec<Span>) {
    let services = Services {
        settings: Arc::new(settings),
        vocabulary: Arc::new(Vocabulary::read(&Store::memory(), Category::Other, true)),
        language_model: Some(LanguageModel::new(llm, cooling)),
    };
    let (text, trace) = traced(|| (STEP.build)(&services).apply(context.spoken.clone(), context));
    let asked = trace
        .spans()
        .into_iter()
        .filter(|span| span.stage == Stage::Model)
        .collect();
    (text, asked)
}

fn dictation() -> TextContext {
    heard(Part::Dictation, Category::Other, SAID)
}

#[test]
fn a_good_answer_replaces_the_text_and_is_timed() {
    let llm = Scripted::new(vec![Ok("The plan is to ship it on Thursday morning.".into())]);
    let mut context = dictation();
    let (text, asked) = ask_traced(Settings::default(), &llm, false, &mut context);
    assert_eq!(text, "The plan is to ship it on Thursday morning.");
    assert!(context.rewritten && context.fallback.is_none());
    assert_eq!(context.answered, Some(true));
    let [asked] = asked[..] else { panic!("one model call") };
    assert_eq!(asked.detail.words, Some(10));
    assert!(asked.detail.model.is_some());
    assert!(llm.seen.borrow()[0].1.contains(SAID));
}

#[test]
fn an_answer_that_is_not_a_cleanup_keeps_the_text_and_says_why() {
    let llm = Scripted::new(vec![Ok("Sure! Here is a poem about shipping on Thursday.".into())]);
    let mut context = dictation();
    let (text, asked) = ask_traced(Settings::default(), &llm, false, &mut context);
    assert_eq!(text, SAID);
    assert!(!context.rewritten);
    assert_eq!(context.answered, Some(false));
    assert!(context.fallback.unwrap().contains("did not look like a cleanup"));
    assert!(asked[0].detail.model.is_some());
}

#[test]
fn a_failed_model_keeps_the_text_and_reports_the_failure() {
    let llm = Scripted::new(vec![Err("Could not reach 127.0.0.1:11434. Is it running?".into())]);
    let mut context = dictation();
    let (text, asked) = ask_traced(Settings::default(), &llm, false, &mut context);
    assert_eq!(text, SAID);
    assert_eq!(context.answered, Some(false));
    assert_eq!(
        context.fallback.as_deref(),
        Some("Could not reach 127.0.0.1:11434. Is it running?")
    );
    assert_eq!(asked[0].detail.model, None);
}

#[test]
fn an_empty_answer_for_only_hesitations_discards_the_dictation() {
    let llm = Scripted::new(vec![Ok("EMPTY".into())]);
    let mut settings = Settings::default();
    settings.rewrite.min_words = 0;
    let mut context = heard(Part::Dictation, Category::Other, "um uh");
    let text = ask(settings, &llm, false, &mut context);
    assert_eq!(text, "");
    assert!(context.discarded && !context.rewritten);
    let llm = Scripted::new(vec![Ok("EMPTY".into())]);
    let mut context = dictation();
    assert_eq!(ask(Settings::default(), &llm, false, &mut context), SAID);
    assert!(!context.discarded && context.fallback.is_some());
}

#[test]
fn a_cooling_model_is_not_asked() {
    let llm = Scripted::new(vec![]);
    let mut context = dictation();
    let (text, asked) = ask_traced(Settings::default(), &llm, true, &mut context);
    assert_eq!(text, SAID);
    assert!(context.fallback.unwrap().contains("temporarily skipped"));
    assert_eq!((asked.len(), context.answered), (0, None));
    assert!(llm.seen.borrow().is_empty());
}

#[test]
fn the_model_is_not_asked_when_cleanup_is_off_disabled_or_too_short() {
    let llm = Scripted::new(vec![]);
    let mut disabled = Settings::default();
    disabled.rewrite.enabled = false;
    let mut demanding = Settings::default();
    demanding.rewrite.min_words = 11;
    for settings in [raw_mode(), disabled, demanding] {
        let mut context = dictation();
        let (text, asked) = ask_traced(settings, &llm, false, &mut context);
        assert_eq!(text, SAID);
        assert_eq!((context.fallback, asked.is_empty()), (None, true));
    }
    let mut context = heard(Part::Dictation, Category::Other, "sounds good");
    assert_eq!(ask(Settings::default(), &llm, false, &mut context), "sounds good");
    assert!(llm.seen.borrow().is_empty());
}

#[test]
fn without_a_model_the_step_changes_nothing() {
    let services = super::services(Settings::default(), &Store::memory());
    let mut context = dictation();
    let (text, trace) = traced(|| (STEP.build)(&services).apply(SAID.into(), &mut context));
    assert_eq!(text, SAID);
    assert_eq!((context.fallback, trace.spans().is_empty()), (None, true));
}

#[test]
fn a_short_block_counts_the_words_said_before_it() {
    let llm = Scripted::new(vec![Ok("Sounds good.".into())]);
    let mut context = heard(Part::Block { said: 40, last: true }, Category::Other, "sounds good");
    assert_eq!(ask(Settings::default(), &llm, false, &mut context), "Sounds good.");
    assert!(context.rewritten);
}

#[test]
fn the_model_is_told_the_destination_vocabulary_examples_and_what_came_before() {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    store
        .add_example(Category::Work, "uh ping me", "Ping me.", NOW)
        .unwrap();
    let llm = Scripted::new(vec![Ok("Tell Sumedh the plan.".into())]);
    let services = Services {
        settings: Arc::new(Settings::default()),
        vocabulary: Arc::new(Vocabulary::read(&store, Category::Work, true)),
        language_model: Some(LanguageModel::new(&llm, false)),
    };
    let target = Target {
        app: "Slack".into(),
        ..Target::default()
    };
    let part = Part::Block { said: 40, last: true };
    let mut context = TextContext::new(part, "We met today.", &target, Category::Work);
    context.hear("tell sumit the plan for the launch today");
    (STEP.build)(&services).apply(context.spoken.clone(), &mut context);
    let (system, user) = llm.seen.borrow()[0].clone();
    assert!(system.contains("Destination: Work messages") && system.contains("Sumedh"));
    assert!(system.contains("RAW: uh ping me\nRESULT: Ping me."));
    assert!(user.contains("typing into Slack") && user.contains("EARLIER") && user.contains("We met today."));
}
