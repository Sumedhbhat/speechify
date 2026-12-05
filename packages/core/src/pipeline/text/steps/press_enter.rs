use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::Services;
use crate::settings::Settings;
use regex::Regex;
use std::sync::{Arc, LazyLock};

pub const STEP: TextStepFactory = TextStepFactory {
    name: "press_enter",
    priority: 10,
    scope: Scope::Piece,
    build,
};

pub static PRESS_ENTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(^|[\s,.;:]+)press enter[\s.!]*$").unwrap());

pub struct PressEnter {
    settings: Arc<Settings>,
}

impl TextStep for PressEnter {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        if !context.last() || !self.settings.press_enter || !PRESS_ENTER.is_match(&text) {
            return text;
        }
        let text = PRESS_ENTER.replace(&text, "").trim().to_string();
        context.press_enter = true;
        context.hear(&text);
        text
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(PressEnter {
        settings: Arc::clone(&services.settings),
    })
}

inventory::submit! {
    DictationStep(STEP)
}
