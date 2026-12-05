use super::{Part, Scope, TextChain, TextContext, TextStepFactory};
use crate::context::{Category, Target};
use crate::pipeline::record::StepRun;
use crate::pipeline::Composed;
use crate::services::Services;
use crate::trace::Timed;

#[derive(Debug)]
pub struct Cleaned {
    pub composed: Option<Composed>,
    pub spoken: String,
    pub asked: Option<Timed>,
    pub answered: Option<bool>,
    pub fired: Vec<usize>,
    pub steps: Vec<StepRun>,
}

pub struct Where<'t> {
    pub part: Part,
    pub before: &'t str,
    pub target: &'t Target,
    pub category: Category,
    pub recording: bool,
}

pub fn clean_part(raw: &str, at: &Where, factories: &[&'static TextStepFactory], services: &Services) -> Cleaned {
    let chain = TextChain::build(factories, services);
    let mut context = TextContext::new(at.part, at.before, at.target, at.category);
    let heard = raw.trim().to_string();
    context.hear(&heard);
    let mut steps = vec![];
    let record = at.recording.then_some(&mut steps);
    let text = chain.run(Scope::Piece, heard, &mut context, record);
    let composed = Composed {
        text,
        rewritten: context.rewritten,
        fixes: context.edits.total(),
        press_enter: context.press_enter,
        rewrite_ms: context.rewrite_ms,
        fallback: context.fallback.clone(),
        fired: vec![],
    };
    let kept = !context.discarded && (!composed.text.is_empty() || composed.press_enter);
    Cleaned {
        composed: kept.then_some(composed),
        spoken: context.spoken,
        asked: context.asked,
        answered: context.answered,
        fired: context.fired,
        steps,
    }
}
