use super::record::StepRun;
use super::text::steps::press_enter::PRESS_ENTER;
use super::text::{clean_part, dictation_steps, Cleaned, Composed, Part, TextStepFactory, Where};
use crate::context::{Category, Target};
use crate::llm::Rewriter;
use crate::services::{LanguageModel, RewriteCircuit, Services, Vocabulary};
use crate::settings::{Cleanup, Settings};
use crate::store::Store;
use crate::trace::Timed;
use std::sync::Arc;

pub struct Destination<'a> {
    pub target: &'a Target,
    pub category: Category,
    pub settings: &'a Settings,
    pub store: &'a Store,
    pub rewriter: Option<&'a dyn Rewriter>,
}

impl Destination<'_> {
    pub(crate) fn asks_model(&self) -> bool {
        let rewrite = &self.settings.rewrite;
        rewrite.enabled && rewrite.level != Cleanup::None && self.rewriter.is_some()
    }
}

pub(crate) struct CleanedPart {
    pub composed: Option<Composed>,
    pub asked: Option<Timed>,
    pub steps: Vec<StepRun>,
}

pub fn compose(
    raw: &str,
    target: &Target,
    category: Category,
    settings: &Settings,
    store: &Store,
    rewriter: Option<&dyn Rewriter>,
) -> Option<Composed> {
    compose_guarded(
        raw,
        target,
        category,
        settings,
        store,
        rewriter,
        (&mut RewriteCircuit::default(), 0),
    )
}

pub fn compose_guarded(
    raw: &str,
    target: &Target,
    category: Category,
    settings: &Settings,
    store: &Store,
    rewriter: Option<&dyn Rewriter>,
    circuit: (&mut RewriteCircuit, u64),
) -> Option<Composed> {
    let to = Destination {
        target,
        category,
        settings,
        store,
        rewriter,
    };
    compose_part(raw, &to, circuit, Part::Dictation, "", dictation_steps(), false).composed
}

pub(crate) fn spoken_words(raw: &str, to: &Destination, last: bool) -> usize {
    let heard = raw.trim();
    if last && to.settings.press_enter {
        PRESS_ENTER.replace(heard, "").split_whitespace().count()
    } else {
        heard.split_whitespace().count()
    }
}

pub(crate) fn services<'a>(to: &Destination<'a>, cooling: bool, words: usize, said: usize) -> Services<'a> {
    let long_enough = words > 0 && words + said >= to.settings.rewrite.min_words;
    let for_model = to.asks_model() && !cooling && long_enough;
    Services {
        settings: Arc::new(to.settings.clone()),
        vocabulary: Arc::new(Vocabulary::read(to.store, to.category, for_model)),
        language_model: to.rewriter.map(|rewriter| LanguageModel::new(rewriter, cooling)),
    }
}

pub(crate) fn compose_part(
    raw: &str,
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
    part: Part,
    before: &str,
    factories: &[&'static TextStepFactory],
    record_steps: bool,
) -> CleanedPart {
    let (said, last) = match part {
        Part::Block { said, last } => (said, last),
        Part::Dictation => (0, true),
    };
    let words = spoken_words(raw, to, last);
    let services = services(to, circuit.cooling(now_ms), words, said);
    let at = Where {
        part,
        before,
        target: to.target,
        category: to.category,
        record_steps,
    };
    compose_with(raw, &at, to, &services, (circuit, now_ms), factories)
}

pub(crate) fn compose_with(
    raw: &str,
    at: &Where,
    to: &Destination,
    services: &Services,
    circuit: (&mut RewriteCircuit, u64),
    factories: &[&'static TextStepFactory],
) -> CleanedPart {
    let cleaned = clean_part(raw, at, factories, services);
    conclude(cleaned, &services.vocabulary, to, circuit, at.part == Part::Dictation)
}

pub(crate) fn conclude(
    cleaned: Cleaned,
    vocabulary: &Vocabulary,
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
    whole: bool,
) -> CleanedPart {
    if let Some(success) = cleaned.answered {
        circuit.record(now_ms, success);
    }
    let mut composed = cleaned.composed;
    if whole {
        let _ = to.store.record_hits(&vocabulary.rules, &cleaned.fired);
    } else if let Some(block) = composed.as_mut() {
        block.fired = vocabulary.rules.origins_of(&cleaned.fired);
    }
    CleanedPart {
        composed,
        asked: cleaned.asked,
        steps: cleaned.steps,
    }
}
