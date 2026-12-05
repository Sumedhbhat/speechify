use crate::llm::{cleanup_prompt, vet_cleanup_after, Brief};
use crate::pipeline::text::{DictationStep, Scope, TextContext, TextStep, TextStepFactory};
use crate::services::{LanguageModel, Services, Vocabulary};
use crate::settings::{Cleanup, Settings};
use crate::trace::{self, Detail, Stage, Timed};
use std::sync::Arc;
use std::time::Instant;

pub const NAME: &str = "language_model";
pub const PRIORITY: u16 = 90;

const COOLING: &str = "Language model temporarily skipped after repeated rewrite failures";
const NOT_A_CLEANUP: &str =
    "The language model's answer did not look like a cleanup, so the built-in formatter was used";

pub struct ModelCleanup<'a> {
    settings: Arc<Settings>,
    vocabulary: Arc<Vocabulary>,
    model: Option<LanguageModel<'a>>,
}

impl ModelCleanup<'_> {
    fn wanted(&self, context: &TextContext) -> bool {
        let rewrite = &self.settings.rewrite;
        rewrite.level != Cleanup::None && rewrite.enabled && context.words + context.said() >= rewrite.min_words
    }

    fn ask(&self, model: &LanguageModel, context: &mut TextContext) -> crate::Result<Option<String>> {
        let settings = &self.settings;
        let brief = Brief {
            level: settings.rewrite.level,
            style: context.category.style(&settings.styles),
            category: context.category,
            spelling: settings.spelling,
            numbers: settings.numbers,
            target: &context.target,
            vocabulary: &self.vocabulary.terms,
            examples: &self.vocabulary.examples,
            before: &context.before,
        };
        let (system, user) = cleanup_prompt(&context.spoken, &brief);
        let start = Instant::now();
        let answer = model.rewrite_timed(&system, &user);
        let took = start.elapsed();
        context.rewrite_ms = took.as_millis() as u32;
        context.asked = Some(Timed {
            stage: Stage::Model,
            start,
            took,
            detail: Detail {
                words: trace::words(&context.spoken),
                model: answer.as_ref().ok().map(|(_, time)| *time),
                ..Detail::default()
            },
        });
        let vetted = answer.map(|(text, _)| vet_cleanup_after(&context.spoken, &text, &context.before));
        context.answered = Some(matches!(vetted, Ok(Some(_))));
        vetted
    }
}

impl TextStep for ModelCleanup<'_> {
    fn apply(&self, text: String, context: &mut TextContext) -> String {
        let Some(model) = self.model.as_ref().filter(|_| self.wanted(context)) else {
            return text;
        };
        if model.cooling() {
            context.fallback = Some(COOLING.into());
            return text;
        }
        match self.ask(model, context) {
            Ok(Some(answer)) if answer.is_empty() => {
                context.discarded = true;
                answer
            }
            Ok(Some(answer)) => {
                context.rewritten = true;
                answer
            }
            Ok(None) => {
                context.fallback = Some(NOT_A_CLEANUP.into());
                text
            }
            Err(error) => {
                context.fallback = Some(error);
                text
            }
        }
    }
}

pub fn build<'a>(services: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(ModelCleanup {
        settings: Arc::clone(&services.settings),
        vocabulary: Arc::clone(&services.vocabulary),
        model: services.language_model.clone(),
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
