use super::record::StepRun;
use super::text::{clean_part, dictation_steps, Cleaned, Part, TextStepFactory, Where};
use crate::context::{Category, Target};
use crate::llm::Rewriter;
use crate::services::{LanguageModel, RewriteCircuit, Services, Vocabulary};
use crate::settings::Settings;
use crate::store::Store;
use crate::trace::Timed;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Composed {
    pub text: String,
    pub rewritten: bool,
    pub fixes: u32,
    pub press_enter: bool,
    pub rewrite_ms: u32,
    pub fallback: Option<String>,
    pub fired: Vec<(bool, i64)>,
}

pub struct Destination<'a> {
    pub target: &'a Target,
    pub category: Category,
    pub settings: &'a Settings,
    pub store: &'a Store,
    pub rewriter: Option<&'a dyn Rewriter>,
}

pub(crate) struct Piece {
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
    compose_part(raw, &to, circuit, (Part::Whole, ""), dictation_steps(), false).composed
}

pub(crate) fn services<'a>(to: &Destination<'a>, cooling: bool) -> Services<'a> {
    Services {
        settings: Arc::new(to.settings.clone()),
        vocabulary: Arc::new(Vocabulary::read(to.store, to.category, to.rewriter.is_some())),
        language_model: to.rewriter.map(|rewriter| LanguageModel::new(rewriter, cooling)),
    }
}

pub(crate) fn compose_part(
    raw: &str,
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
    (part, before): (Part, &str),
    factories: &[&'static TextStepFactory],
    recording: bool,
) -> Piece {
    let services = services(to, circuit.cooling(now_ms));
    let at = Where {
        part,
        before,
        target: to.target,
        category: to.category,
        recording,
    };
    let cleaned = clean_part(raw, &at, factories, &services);
    conclude(
        cleaned,
        &services.vocabulary,
        to,
        (circuit, now_ms),
        part == Part::Whole,
    )
}

pub(crate) fn conclude(
    cleaned: Cleaned,
    vocabulary: &Vocabulary,
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
    whole: bool,
) -> Piece {
    if let Some(success) = cleaned.answered {
        circuit.record(now_ms, success);
    }
    let mut composed = cleaned.composed;
    if whole {
        let _ = to.store.record_hits(&vocabulary.rules, &cleaned.fired);
    } else if let Some(block) = composed.as_mut() {
        block.fired = vocabulary.rules.origins_of(&cleaned.fired);
    }
    Piece {
        composed,
        asked: cleaned.asked,
        steps: cleaned.steps,
    }
}
