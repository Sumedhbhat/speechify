use super::formatting;
use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::Settings;
use std::sync::Arc;

pub const NAME: &str = "spelling";
pub const PRIORITY: u16 = 110;

pub struct Spelling {
    settings: Arc<Settings>,
}

impl TextStep for Spelling {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if !formatting(&self.settings, context) {
            return text;
        }
        crate::format::spelling::apply(&text, self.settings.spelling, &mut context.edits)
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Spelling {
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
