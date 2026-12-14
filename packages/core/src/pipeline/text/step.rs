use super::TextContext;
use crate::services::Services;
use crate::settings::Cleanup;
use crate::trace;

type Transform = fn(String, &mut TextContext, &Services) -> String;

pub enum Step {
    Always(&'static str, Transform),
    Formatting(&'static str, Transform),
}

impl Step {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Always(name, _) | Self::Formatting(name, _) => name,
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
        fields(stage = %"text", step = %self.name(), changed, before, after)
    )]
    fn run(&self, text: String, context: &mut TextContext, services: &Services) -> String {
        let raw = !context.rewritten && services.settings.rewrite.level == Cleanup::None;
        let transform = match self {
            Self::Formatting(..) if context.literal() || raw => return text,
            Self::Formatting(_, transform) | Self::Always(_, transform) => transform,
        };
        let before = trace::recording().then(|| text.clone());
        let after = transform(text, context, services);
        if let Some(before) = before {
            trace::changed(before != after, &before, &after);
        }
        after
    }
}
