use super::command::rewrite_selection;
use super::compose::{compose_dictation, Destination};
use super::live::{finish_blocks, Draft};
use super::recognize::Transcript;
use super::request::{paste_form, record_cleanup, recorded, Outcome, Request};
use super::text::{CleanStep, Cleaner};
use super::Composed;
use crate::asr::{Hint, Recognizer};
use crate::context::{categorize, Category, Target};
use crate::llm::Rewriter;
use crate::services::RewriteCircuit;
use crate::settings::Settings;
use crate::store::{Dictation, Store};
use crate::trace::{Span, Stage, Trace};
use crate::{audio, format, Result};
use std::sync::LazyLock;

pub static DICTATION_CLEANER: LazyLock<Cleaner> = LazyLock::new(|| {
    use CleanStep::*;
    Cleaner::new([
        PressEnter,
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

pub fn run(
    request: &Request,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
) -> Result<Outcome> {
    DictationPipeline::new(settings, store, recognizer, rewriter).finish(
        request,
        &mut Draft::default(),
        (&mut RewriteCircuit::default(), 0),
    )
}

pub struct DictationPipeline<'a> {
    settings: &'a Settings,
    store: &'a Store,
    recognizer: &'a mut dyn Recognizer,
    rewriter: Option<&'a dyn Rewriter>,
}

impl<'a> DictationPipeline<'a> {
    pub fn new(
        settings: &'a Settings,
        store: &'a Store,
        recognizer: &'a mut dyn Recognizer,
        rewriter: Option<&'a dyn Rewriter>,
    ) -> Self {
        Self {
            settings,
            store,
            recognizer,
            rewriter,
        }
    }

    fn destination<'t>(&self, target: &'t Target) -> Destination<'t>
    where
        'a: 't,
    {
        Destination {
            target,
            category: categorize(target, &self.store.rules()),
            settings: self.settings,
            store: self.store,
            rewriter: self.rewriter,
        }
    }

    pub fn listen(
        &mut self,
        draft: &mut Draft,
        pending: &[f32],
        target: &Target,
        command: bool,
        circuit: (&mut RewriteCircuit, u64),
    ) {
        let vocabulary = self.store.vocabulary();
        let hint = Hint {
            language: &self.settings.speech.language,
            vocabulary: &vocabulary,
            previous: "",
        };
        let advanced = matches!(draft.live.advance(pending, self.recognizer, &hint), Ok(true));
        if !command && (advanced || draft.cleaning()) {
            draft.clean(&self.destination(target), circuit);
        }
    }

    pub fn finish(
        &mut self,
        request: &Request,
        draft: &mut Draft,
        (circuit, now_ms): (&mut RewriteCircuit, u64),
    ) -> Result<Outcome> {
        let _trace = draft.trace().enter();
        let to = self.destination(&request.target);
        let (vocabulary, heard) = self.hear(request, draft, to.category)?;
        let Some(heard) = heard else { return Ok(Outcome::Silent) };
        if heard.raw.is_empty() {
            return Ok(Outcome::Nothing);
        }
        let (text, press_enter) = if request.command {
            (
                rewrite_selection(request.selection, &heard.raw, &vocabulary, self.rewriter)?,
                false,
            )
        } else {
            if draft.cleaning() {
                draft.settle(&to, (circuit, now_ms));
            }
            let Some(composed) = clean_up(draft, &heard, &to, (circuit, now_ms)) else {
                return Ok(Outcome::Nothing);
            };
            (composed.text, composed.press_enter)
        };
        let mut record = Dictation {
            raw: heard.raw,
            heard: heard.heard,
            text,
            ..recorded(draft.trace())?
        };
        time(&mut record, draft.trace());
        let paste = if request.command { record.text.clone() } else { paste_form(&record.text, to.category) };
        Ok(Outcome::Text {
            paste,
            record: Box::new(record),
            press_enter,
        })
    }

    #[tracing::instrument(
        name = "speech",
        skip_all,
        fields(
            dictation.created_at = request.clock.now,
            dictation.offset_min = request.clock.offset_min,
            dictation.app = request.target.app.as_str(),
            dictation.process = request.target.process.as_str(),
            dictation.title = request.target.title.as_str(),
            dictation.command = request.command,
            dictation.duration_ms = request.audio.len() as u64 * 1000 / audio::RATE as u64,
            dictation.speech_model = self.recognizer.name(),
            dictation.category = category.name().as_str(),
            dictation.speech_ms,
        )
    )]
    fn hear(
        &mut self,
        request: &Request,
        draft: &mut Draft,
        category: Category,
    ) -> Result<(Vec<String>, Option<Transcript>)> {
        let vocabulary = self.store.vocabulary();
        let hint = Hint {
            language: &self.settings.speech.language,
            vocabulary: &vocabulary,
            previous: "",
        };
        let heard = draft.live.finish(request.audio, self.recognizer, &hint)?;
        if let Some(transcript) = &heard {
            tracing::Span::current().record("dictation.speech_ms", transcript.speech_ms);
        }
        Ok((vocabulary, heard))
    }
}

#[tracing::instrument(
    name = "cleanup",
    skip_all,
    fields(dictation.words, dictation.rewritten, dictation.rewrite_model, dictation.fixes)
)]
fn clean_up(
    draft: &mut Draft,
    heard: &Transcript,
    to: &Destination,
    circuit: (&mut RewriteCircuit, u64),
) -> Option<Composed> {
    let blocks = std::mem::take(&mut draft.blocks);
    let rest = &heard.parts[draft.used.min(heard.parts.len())..];
    let composed = if draft.used == 0 || draft.whole || heard.revised || format::reaches_back(&rest.join(" ")) {
        compose_dictation(&heard.raw, to, circuit)
    } else {
        finish_blocks(blocks, rest, to, circuit)
    }?;
    record_cleanup(&composed.text, composed.rewritten, to.rewriter);
    tracing::Span::current().record("dictation.fixes", composed.fixes);
    Some(composed)
}

fn time(record: &mut Dictation, trace: &Trace) {
    record.trace = trace.spans();
    record.steps = trace.steps();
    let last = |stage: Stage| record.trace.iter().rfind(|span| span.stage == stage).copied();
    let speech = last(Stage::Speech).unwrap_or_default();
    let cleanup = last(Stage::Cleanup).unwrap_or_default();
    let end = |span: &Span| span.at_ms + i64::from(span.ms);
    let asked = record.trace.iter().filter(|span| span.stage == Stage::Model);
    let during = |span: &&Span| (cleanup.at_ms..=end(&cleanup)).contains(&span.at_ms);
    let finished = record.trace.iter().map(end).max().unwrap_or_default();
    record.asr_ms = speech.ms;
    record.rewrite_ms = asked.filter(during).map(|span| span.ms).sum();
    record.total_ms = u32::try_from(finished - speech.at_ms).unwrap_or_default();
}
