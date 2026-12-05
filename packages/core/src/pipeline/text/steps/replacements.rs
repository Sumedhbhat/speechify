use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::{Services, Vocabulary};
use std::sync::Arc;

pub const NAME: &str = "replacements";
pub const PRIORITY: u16 = 120;

pub struct Replacements {
    vocabulary: Arc<Vocabulary>,
}

impl TextStep for Replacements {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        let (text, fired) = crate::format::apply_replacements(&text, &self.vocabulary.rules.replacements);
        context.edits.replacements += fired.len() as u32;
        context.fired.extend(fired);
        text
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Replacements {
        vocabulary: Arc::clone(&services.vocabulary),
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
