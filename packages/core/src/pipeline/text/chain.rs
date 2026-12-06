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

#[derive(Debug)]
pub struct Checkpoint {
    pub text: String,
    pub context: TextContext,
    pub next: usize,
    pub recorded: Option<usize>,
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
        self.run_from(0, scope, text, context, record, None)
    }

    pub fn run_from(
        &self,
        first: usize,
        scope: Scope,
        text: String,
        context: &mut TextContext,
        mut record: Option<&mut Vec<StepRun>>,
        mut checkpoint: Option<&mut Option<Checkpoint>>,
    ) -> String {
        let steps = self.steps.iter().enumerate().skip(first);
        let steps = steps.filter(|(_, built)| built.scope == scope);
        steps.fold(text, |text, (index, built)| {
            if context.spoken.is_empty() || context.discarded {
                return text;
            }
            let rewritten = context.rewritten;
            let before = record.is_some().then(|| (text.clone(), Instant::now()));
            let after = built.step.apply(text, context);
            if let (Some(record), Some((before, start))) = (record.as_deref_mut(), before) {
                let took = start.elapsed();
                record.push(StepRun::new("text", built.name, start, took, before, after.clone()));
            }
            if let Some(slot) = checkpoint.as_deref_mut().filter(|_| context.rewritten && !rewritten) {
                *slot = Some(Checkpoint {
                    text: after.clone(),
                    context: context.clone(),
                    next: index + 1,
                    recorded: record.as_deref().map(Vec::len),
                });
            }
            after
        })
    }
}
