use super::formatting;
use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::{Settings, Style as Styling};
use std::sync::Arc;

pub const NAME: &str = "style";
pub const PRIORITY: u16 = 140;

pub struct Style {
    settings: Arc<Settings>,
}

impl TextStep for Style {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if !formatting(&self.settings, context) {
            return text;
        }
        let style = if context.whole() { context.category.style(&self.settings.styles) } else { Styling::Formal };
        crate::format::apply_style(&text, style)
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Style {
        settings: Arc::clone(&services.settings),
    })
}

inventory::submit! {
    DictationStep(TextStepFactory {
        name: NAME,
        priority: PRIORITY,
        scope: Scope::Piece,
        build,
    })
}
