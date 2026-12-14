use super::{CleanStep, Composed, TextContext};
use crate::context::Category;
use crate::services::Services;

#[derive(Debug)]
pub struct Cleaned {
    pub composed: Option<Composed>,
    pub answered: Option<bool>,
    pub fired: Vec<usize>,
}

#[derive(Debug)]
pub(crate) enum CleanupResult {
    Finished(Cleaned),
    Rewritten { text: String, context: TextContext },
}

pub struct Cleaner {
    steps: Vec<CleanStep>,
    after_model: usize,
}

impl Cleaner {
    pub fn new(steps: impl Into<Vec<CleanStep>>) -> Self {
        let mut steps = steps.into();
        steps.sort_unstable_by_key(|step| step.priority());
        steps.dedup();
        let after_model = steps.partition_point(|step| step.priority() <= CleanStep::LanguageModel.priority());
        Self { steps, after_model }
    }

    pub fn clean(&self, raw: &str, context: TextContext, services: &Services) -> Cleaned {
        let category = context.category;
        let result = self.start(raw, context, services);
        self.finish(result, category, services)
    }

    pub(crate) fn start(&self, raw: &str, mut context: TextContext, services: &Services) -> CleanupResult {
        let mut text = raw.trim().to_string();
        context.hear(&text);
        for step in &self.steps[..self.after_model] {
            text = step.apply(text, &mut context, services);
        }
        if context.rewritten {
            CleanupResult::Rewritten { text, context }
        } else {
            CleanupResult::Finished(self.finish_text(text, context, services))
        }
    }

    pub(crate) fn finish(&self, result: CleanupResult, category: Category, services: &Services) -> Cleaned {
        match result {
            CleanupResult::Finished(cleaned) => cleaned,
            CleanupResult::Rewritten { text, mut context } => {
                context.category = category;
                self.finish_text(text, context, services)
            }
        }
    }

    fn finish_text(&self, mut text: String, mut context: TextContext, services: &Services) -> Cleaned {
        for step in &self.steps[self.after_model..] {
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
            answered: context.answered,
            fired: context.fired,
        }
    }
}
