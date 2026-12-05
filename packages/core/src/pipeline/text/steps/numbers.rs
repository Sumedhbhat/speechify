use super::formatting;
use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::Settings;
use std::sync::Arc;

pub const NAME: &str = "numbers";
pub const PRIORITY: u16 = 70;

pub struct Numbers {
    settings: Arc<Settings>,
}

impl TextStep for Numbers {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if !formatting(&self.settings, context) {
            return text;
        }
        crate::format::numbers::apply(&text, self.settings.numbers, &mut context.edits)
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Numbers {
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
