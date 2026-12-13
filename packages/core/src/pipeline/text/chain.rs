use super::context::TextContext;
use super::step::{Scope, TextStep, TextStepFactory};
use crate::services::Services;
use crate::trace;

struct Built<'a> {
    name: &'static str,
    scope: Scope,
    step: Box<dyn TextStep + 'a>,
}

impl Built<'_> {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if context.spoken.is_empty() || context.discarded {
            return text;
        }
        self.run(text, context)
    }

    #[tracing::instrument(
        name = "step",
        skip_all,
        fields(stage = %"text", step = %self.name, changed, before, after)
    )]
    fn run(&self, text: String, context: &mut TextContext) -> String {
        if !trace::recording() {
            return self.step.apply(text, context);
        }
        let before = text.clone();
        let after = self.step.apply(text, context);
        trace::changed(before != after, &before, &after);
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

    pub fn run(&self, scope: Scope, text: String, context: &mut TextContext) -> String {
        self.run_from(0, scope, text, context)
    }

    pub(crate) fn run_from(&self, first: usize, scope: Scope, text: String, context: &mut TextContext) -> String {
        self.from(first, scope)
            .fold(text, |text, (_, built)| built.apply(text, context))
    }

    pub(crate) fn run_until_rewritten(
        &self,
        scope: Scope,
        mut text: String,
        context: &mut TextContext,
    ) -> (String, Option<usize>) {
        for (index, built) in self.from(0, scope) {
            text = built.apply(text, context);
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
