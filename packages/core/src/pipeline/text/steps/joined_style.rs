use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::Settings;
use std::sync::Arc;

pub const NAME: &str = "joined_style";
pub const PRIORITY: u16 = 200;

pub struct JoinedStyle {
    settings: Arc<Settings>,
}

impl TextStep for JoinedStyle {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if context.literal() {
            return text;
        }
        crate::format::apply_style(&text, context.category.style(&self.settings.styles))
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(JoinedStyle {
        settings: Arc::clone(&services.settings),
    })
}

inventory::submit! {
    DictationStep(TextStepFactory {
        name: NAME,
        priority: PRIORITY,
        scope: Scope::Whole,
        build,
    })
}
