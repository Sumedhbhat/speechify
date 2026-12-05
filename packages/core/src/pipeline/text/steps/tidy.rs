use super::formatting;
use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::Settings;
use std::sync::Arc;

pub const STEP: TextStepFactory = TextStepFactory {
    name: "tidy",
    priority: 130,
    scope: Scope::Piece,
    build,
};

pub struct Tidy {
    settings: Arc<Settings>,
}

impl TextStep for Tidy {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if !formatting(&self.settings, context) {
            return text;
        }
        crate::format::tidy::tidy(&text)
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Tidy {
        settings: Arc::clone(&services.settings),
    })
}

inventory::submit! {
    DictationStep(STEP)
}
