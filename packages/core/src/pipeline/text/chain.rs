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

impl Built<'_> {
    fn apply(&self, text: String, context: &mut TextContext, record: Option<&mut Vec<StepRun>>) -> String {
        if context.spoken.is_empty() || context.discarded {
            return text;
        }
        let before = record.is_some().then(|| (text.clone(), Instant::now()));
        let after = self.step.apply(text, context);
        if let (Some(record), Some((before, start))) = (record, before) {
            let took = start.elapsed();
            record.push(StepRun::new("text", self.name, start, took, before, after.clone()));
        }
        after
    }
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
        self.run_from(0, scope, text, context, record)
    }

    pub(crate) fn run_from(
        &self,
        first: usize,
        scope: Scope,
        text: String,
        context: &mut TextContext,
        mut record: Option<&mut Vec<StepRun>>,
    ) -> String {
        self.from(first, scope).fold(text, |text, (_, built)| {
            built.apply(text, context, record.as_deref_mut())
        })
    }

    pub(crate) fn run_until_rewritten(
        &self,
        scope: Scope,
        mut text: String,
        context: &mut TextContext,
        mut record: Option<&mut Vec<StepRun>>,
    ) -> (String, Option<usize>) {
        for (index, built) in self.from(0, scope) {
            text = built.apply(text, context, record.as_deref_mut());
            if context.rewritten {
                return (text, Some(index + 1));
            }
        }
        (text, None)
    }

    fn from(&self, first: usize, scope: Scope) -> impl Iterator<Item = (usize, &Built<'a>)> {
        let steps = self.steps.iter().enumerate().skip(first);
        steps.filter(move |(_, built)| built.scope == scope)
    }
}
