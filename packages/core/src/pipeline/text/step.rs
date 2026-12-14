use super::TextContext;
use crate::services::Services;
use crate::settings::Cleanup;
use crate::trace;

type Transform = fn(String, &mut TextContext, &Services) -> String;

pub struct Step {
    pub name: &'static str,
    formatting: bool,
    transform: Transform,
}

impl Step {
    pub(super) const fn new(name: &'static str, transform: Transform) -> Self {
        Self {
            name,
            transform,
            formatting: false,
        }
    }

    pub(super) const fn formatting(name: &'static str, transform: Transform) -> Self {
        Self {
            name,
            transform,
            formatting: true,
        }
    }

    pub fn apply(&self, text: String, context: &mut TextContext, services: &Services) -> String {
        if context.spoken.is_empty() || context.discarded {
            return text;
        }
        self.run(text, context, services)
    }

    #[tracing::instrument(
        name = "step",
        skip_all,
        fields(stage = %"text", step = %self.name, changed, before, after)
    )]
    fn run(&self, text: String, context: &mut TextContext, services: &Services) -> String {
        let raw = !context.rewritten && services.settings.rewrite.level == Cleanup::None;
        if self.formatting && (context.literal() || raw) {
            return text;
        }
        let before = trace::recording().then(|| text.clone());
        let after = (self.transform)(text, context, services);
        if let Some(before) = before {
            trace::changed(before != after, &before, &after);
        }
        after
    }
}
