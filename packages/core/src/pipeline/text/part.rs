use super::{Checkpoint, Composed, Part, Scope, TextChain, TextContext, TextStepFactory};
use crate::context::{Category, Target};
use crate::pipeline::record::StepRun;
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
    pub record_steps: bool,
}

pub fn clean_part(raw: &str, at: &Where, factories: &[&'static TextStepFactory], services: &Services) -> Cleaned {
    clean(raw, at, factories, services, None)
}

pub fn clean_checkpointed(
    raw: &str,
    at: &Where,
    factories: &[&'static TextStepFactory],
    services: &Services,
) -> (Cleaned, Option<Checkpoint>) {
    let mut checkpoint = None;
    let cleaned = clean(raw, at, factories, services, Some(&mut checkpoint));
    (cleaned, checkpoint)
}

pub fn finish_from(
    checkpoint: Checkpoint,
    mut steps: Vec<StepRun>,
    factories: &[&'static TextStepFactory],
    services: &Services,
) -> Cleaned {
    let Checkpoint {
        text,
        mut context,
        next,
        recorded,
    } = checkpoint;
    let record = recorded.map(|recorded| {
        steps.truncate(recorded);
        &mut steps
    });
    let chain = TextChain::build(factories, services);
    let text = chain.run_from(next, Scope::Part, text, &mut context, record, None);
    cleaned(text, context, steps)
}

fn clean(
    raw: &str,
    at: &Where,
    factories: &[&'static TextStepFactory],
    services: &Services,
    checkpoint: Option<&mut Option<Checkpoint>>,
) -> Cleaned {
    let chain = TextChain::build(factories, services);
    let mut context = TextContext::new(at.part, at.before, at.target, at.category);
    let heard = raw.trim().to_string();
    context.hear(&heard);
    let mut steps = vec![];
    let record = at.record_steps.then_some(&mut steps);
    let text = chain.run_from(0, Scope::Part, heard, &mut context, record, checkpoint);
    cleaned(text, context, steps)
}

fn cleaned(text: String, context: TextContext, steps: Vec<StepRun>) -> Cleaned {
    let composed = Composed {
        text,
        rewritten: context.rewritten,
        fixes: context.edits.total(),
        press_enter: context.press_enter,
        rewrite_ms: context.rewrite_ms,
        fallback: context.fallback,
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
