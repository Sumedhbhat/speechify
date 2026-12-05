use super::formatting;
use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::Settings;
use std::sync::Arc;

pub const NAME: &str = "restart";
pub const PRIORITY: u16 = 20;

pub struct Restart {
    settings: Arc<Settings>,
}

impl TextStep for Restart {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if !formatting(&self.settings, context) {
            return text;
        }
        let text = crate::format::restart::apply(&text, &mut context.edits);
        context.correct(&text);
        text
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Restart {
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
