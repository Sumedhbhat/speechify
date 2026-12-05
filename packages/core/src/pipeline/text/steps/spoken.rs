use super::formatting;
use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::Settings;
use std::sync::Arc;

pub const STEP: TextStepFactory = TextStepFactory {
    name: "spoken",
    priority: 60,
    scope: Scope::Piece,
    build,
};

pub struct SpokenPunctuation {
    settings: Arc<Settings>,
}

impl TextStep for SpokenPunctuation {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if !formatting(&self.settings, context) {
            return text;
        }
        crate::format::spoken::apply(&text)
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(SpokenPunctuation {
        settings: Arc::clone(&services.settings),
    })
}

inventory::submit! {
    DictationStep(STEP)
}
