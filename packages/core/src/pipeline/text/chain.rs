use super::context::TextContext;
use super::step::{Scope, TextStep, TextStepFactory};
use crate::pipeline::record::StepRun;
use crate::services::Services;
use std::time::Instant;

struct Built<'a> {
    name: &'static str,
    scope: Scope,
    step: Box<dyn TextStep + 'a>,
}

pub struct TextChain<'a> {
    steps: Vec<Built<'a>>,
}

impl<'a> TextChain<'a> {
    pub fn build(factories: &[&'static TextStepFactory], services: &Services<'a>) -> TextChain<'a> {
        let steps = factories
            .iter()
            .map(|factory| Built {
                name: factory.name,
                scope: factory.scope,
                step: (factory.build)(services),
            })
            .collect();
        TextChain { steps }
    }

    pub fn run(
        &self,
        scope: Scope,
        text: String,
        context: &mut TextContext,
        record: Option<&mut Vec<StepRun>>,
    ) -> String {
        let steps = self.steps.iter().filter(|built| built.scope == scope);
        let Some(record) = record else {
            return steps.fold(text, |text, built| {
                if context.spoken.is_empty() || context.discarded {
                    return text;
                }
                built.step.apply(text, context)
            });
        };
        let mut clock = Instant::now();
        steps.fold(text, |text, built| {
            if context.spoken.is_empty() || context.discarded {
                return text;
            }
            let before = text.clone();
            let after = built.step.apply(text, context);
            let start = std::mem::replace(&mut clock, Instant::now());
            record.push(StepRun {
                stage: "text",
                step: built.name,
                start,
                took: clock - start,
                before,
                after: after.clone(),
            });
            after
        })
    }
}
