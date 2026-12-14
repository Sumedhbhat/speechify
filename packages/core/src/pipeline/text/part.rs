use super::steps::{AFTER_MODEL, BEFORE_MODEL, LANGUAGE_MODEL};
use super::{Composed, TextContext};
use crate::context::Category;
use crate::services::Services;

#[derive(Debug)]
pub struct Cleaned {
    pub composed: Option<Composed>,
    pub spoken: String,
    pub answered: Option<bool>,
    pub fired: Vec<usize>,
}

#[derive(Debug)]
pub(crate) enum Ran {
    Finished(Cleaned),
    Rewritten { text: String, context: TextContext },
}

pub fn clean_part(raw: &str, context: TextContext, services: &Services) -> Cleaned {
    let category = context.category;
    clean_until_rewritten(raw, context, services).finish(category, services)
}

pub(crate) fn clean_until_rewritten(raw: &str, mut context: TextContext, services: &Services) -> Ran {
    let mut text = raw.trim().to_string();
    context.hear(&text);
    for step in BEFORE_MODEL {
        text = step.apply(text, &mut context, services);
    }
    text = LANGUAGE_MODEL.apply(text, &mut context, services);
    if context.rewritten {
        Ran::Rewritten { text, context }
    } else {
        Ran::Finished(finish(text, context, services))
    }
}

impl Ran {
    pub(crate) fn finish(self, category: Category, services: &Services) -> Cleaned {
        match self {
            Self::Finished(cleaned) => cleaned,
            Self::Rewritten { text, mut context } => {
                context.category = category;
                finish(text, context, services)
            }
        }
    }
}

fn finish(mut text: String, mut context: TextContext, services: &Services) -> Cleaned {
    for step in AFTER_MODEL {
        text = step.apply(text, &mut context, services);
    }
    let kept = !context.discarded && (!text.is_empty() || context.press_enter);
    let composed = Composed {
        text,
        rewritten: context.rewritten,
        fixes: context.edits.total(),
        press_enter: context.press_enter,
        fallback: context.fallback,
        fired: vec![],
    };
    Cleaned {
        composed: kept.then_some(composed),
        spoken: context.spoken,
        answered: context.answered,
        fired: context.fired,
    }
}
