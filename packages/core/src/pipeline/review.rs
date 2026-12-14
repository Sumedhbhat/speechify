use super::audio::isolate_speech;
use super::text::{CleanStep, Cleaner, Part, TextContext};
use crate::asr::{strip_tags, Hint, Recognizer};
use crate::context::Target;
use crate::llm::Rewriter;
use crate::services::{Services, Vocabulary};
use crate::settings::{Cleanup, Settings};
use crate::store::{Dictation, Store};
use crate::Result;
use std::sync::{Arc, LazyLock};

static REVIEW_CLEANER: LazyLock<Cleaner> = LazyLock::new(|| {
    use CleanStep::*;
    Cleaner::new([
        Restart,
        Collapse,
        Fillers,
        Backtrack,
        Spoken,
        Numbers,
        Lists,
        LanguageModel,
        Regroup,
        Spelling,
        Replacements,
        Tidy,
        Style,
    ])
});

pub(crate) struct ReviewPipeline<'a> {
    settings: Arc<Settings>,
    store: &'a Store,
    recognizer: &'a mut dyn Recognizer,
    rewriter: Option<&'a dyn Rewriter>,
    vocabulary: Vec<String>,
}

pub(crate) struct Reviewed {
    pub heard: String,
    pub ideal: String,
}

impl<'a> ReviewPipeline<'a> {
    pub(crate) fn new(
        settings: &Settings,
        store: &'a Store,
        recognizer: &'a mut dyn Recognizer,
        rewriter: Option<&'a dyn Rewriter>,
    ) -> Self {
        let mut settings = settings.clone();
        settings.rewrite.min_words = 0;
        settings.rewrite.enabled = true;
        Self {
            settings: Arc::new(settings),
            store,
            recognizer,
            rewriter,
            vocabulary: store.vocabulary(),
        }
    }

    pub(crate) fn run(&mut self, dictation: &Dictation, samples: &[f32]) -> Result<Option<Reviewed>> {
        let trimmed = isolate_speech(self.recognizer, samples)?;
        if trimmed.samples.is_empty() {
            return Ok(None);
        }
        let hint = Hint {
            language: &self.settings.speech.language,
            vocabulary: &self.vocabulary,
            previous: "",
        };
        let heard = strip_tags(&self.recognizer.transcribe(&trimmed.samples, &hint)?);
        let ideal = if dictation.command { String::new() } else { self.clean(dictation, &heard) };
        Ok(Some(Reviewed { heard, ideal }))
    }

    fn clean(&self, dictation: &Dictation, heard: &str) -> String {
        let target = Target {
            app: dictation.app.clone(),
            process: dictation.process.clone(),
            title: dictation.title.clone(),
        };
        let category = dictation.category;
        let context = TextContext::new(Part::Dictation, "", &target, category);
        let for_model =
            self.rewriter.is_some() && self.settings.rewrite.level != Cleanup::None && !heard.trim().is_empty();
        let services = Services {
            settings: Arc::clone(&self.settings),
            vocabulary: Arc::new(Vocabulary::read(self.store, category, for_model)),
            rewriter: self.rewriter,
            cooling: false,
        };
        let cleaned = REVIEW_CLEANER.clean(heard, context, &services);
        let _ = self.store.record_hits(&services.vocabulary.rules, &cleaned.fired);
        cleaned.composed.map(|composed| composed.text).unwrap_or_default()
    }
}
