use super::{Composed, Part, Scope, TextChain, TextContext, TextStepFactory};
use crate::context::{Category, Target};
use crate::services::Services;

#[derive(Debug)]
pub struct Cleaned {
    pub composed: Option<Composed>,
    pub spoken: String,
    pub answered: Option<bool>,
    pub fired: Vec<usize>,
}

pub struct Where<'t> {
    pub part: Part,
    pub before: &'t str,
    pub target: &'t Target,
    pub category: Category,
}

#[derive(Debug)]
pub(crate) enum Ran {
    Finished(Cleaned),
    Rewritten(Rewritten),
}

#[derive(Debug)]
pub(crate) struct Rewritten {
    text: String,
    context: TextContext,
    next: usize,
}

impl Rewritten {
    pub(crate) fn finish(
        self,
        category: Category,
        factories: &[&'static TextStepFactory],
        services: &Services,
    ) -> Cleaned {
        let Rewritten {
            text,
            mut context,
            next,
        } = self;
        context.category = category;
        let chain = TextChain::build(factories, services);
        let text = chain.run_from(next, Scope::Part, text, &mut context);
        cleaned(text, context)
    }
}

pub fn clean_part(raw: &str, at: &Where, factories: &[&'static TextStepFactory], services: &Services) -> Cleaned {
    let chain = TextChain::build(factories, services);
    let (heard, mut context) = hear(raw, at);
    let text = chain.run(Scope::Part, heard, &mut context);
    cleaned(text, context)
}

pub(crate) fn clean_until_rewritten(
    raw: &str,
    at: &Where,
    factories: &[&'static TextStepFactory],
    services: &Services,
) -> Ran {
    let chain = TextChain::build(factories, services);
    let (heard, mut context) = hear(raw, at);
    match chain.run_until_rewritten(Scope::Part, heard, &mut context) {
        (text, None) => Ran::Finished(cleaned(text, context)),
        (text, Some(next)) => Ran::Rewritten(Rewritten { text, context, next }),
    }
}

fn hear(raw: &str, at: &Where) -> (String, TextContext) {
    let mut context = TextContext::new(at.part, at.before, at.target, at.category);
    let heard = raw.trim().to_string();
    context.hear(&heard);
    (heard, context)
}

fn cleaned(text: String, context: TextContext) -> Cleaned {
    let composed = Composed {
        text,
        rewritten: context.rewritten,
        fixes: context.edits.total(),
        press_enter: context.press_enter,
        fallback: context.fallback,
        fired: vec![],
    };
    let kept = !context.discarded && (!composed.text.is_empty() || composed.press_enter);
    Cleaned {
        composed: kept.then_some(composed),
        spoken: context.spoken,
        answered: context.answered,
        fired: context.fired,
    }
}
