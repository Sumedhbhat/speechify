use super::command::rewrite_selection;
use super::compose::{compose_dictation, Destination};
use super::live::{finish_blocks, Draft};
use super::recognize::Transcript;
use super::request::{paste_form, record_cleanup, recorded, Outcome, Request};
use super::text::{dictation_steps, Composed};
use crate::asr::{Hint, Recognizer};
use crate::context::{categorize, Category};
use crate::llm::Rewriter;
use crate::services::RewriteCircuit;
use crate::settings::Settings;
use crate::store::{Dictation, Store};
use crate::trace::{Span, Stage, Trace};
use crate::{audio, format, Result};

pub fn run(
    request: &Request,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
) -> Result<Outcome> {
    run_guarded(
        request,
        settings,
        store,
        recognizer,
        rewriter,
        (&mut RewriteCircuit::default(), 0),
    )
}

pub fn run_guarded(
    request: &Request,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
    circuit: (&mut RewriteCircuit, u64),
) -> Result<Outcome> {
    run_live(
        request,
        &mut Draft::default(),
        settings,
        store,
        recognizer,
        rewriter,
        circuit,
    )
}

pub fn run_live(
    request: &Request,
    draft: &mut Draft,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
) -> Result<Outcome> {
    let _trace = draft.trace().enter();
    let (vocabulary, category, finished) = hear(request, draft, settings, store, recognizer);
    let Some(heard) = finished? else { return Ok(Outcome::Silent) };
    if heard.raw.is_empty() {
        return Ok(Outcome::Nothing);
    }
    let (text, press_enter) = if request.command {
        (
            rewrite_selection(request.selection, &heard.raw, &vocabulary, rewriter)?,
            false,
        )
    } else {
        let to = Destination {
            target: &request.target,
            category,
            settings,
            store,
            rewriter,
        };
        if draft.cleaning() {
            draft.settle(&to, (&mut *circuit, now_ms));
        }
        let parts = (heard.raw.as_str(), heard.parts.as_slice(), heard.revised);
        let Some(composed) = clean_up(draft, parts, &to, (circuit, now_ms)) else {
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
    let paste = if request.command { record.text.clone() } else { paste_form(&record.text, category) };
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
        dictation.speech_model = recognizer.name(),
        dictation.category,
        dictation.speech_ms,
    )
)]
fn hear(
    request: &Request,
    draft: &mut Draft,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
) -> (Vec<String>, Category, Result<Option<Transcript>>) {
    let span = tracing::Span::current();
    let category = categorize(&request.target, &store.rules());
    span.record("dictation.category", category.name().as_str());
    let vocabulary = store.vocabulary();
    let hint = Hint {
        language: &settings.speech.language,
        vocabulary: &vocabulary,
        previous: "",
    };
    let finished = draft.live.finish(request.audio, recognizer, &hint);
    if let Ok(Some(transcript)) = &finished {
        span.record("dictation.speech_ms", transcript.speech_ms);
    }
    (vocabulary, category, finished)
}

#[tracing::instrument(
    name = "cleanup",
    skip_all,
    fields(dictation.words, dictation.rewritten, dictation.rewrite_model, dictation.fixes)
)]
fn clean_up(
    draft: &mut Draft,
    (raw, parts, revised): (&str, &[String], bool),
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
) -> Option<Composed> {
    let blocks = std::mem::take(&mut draft.blocks);
    let (used, whole) = (draft.used, draft.whole);
    let rest = &parts[used.min(parts.len())..];
    let factories = dictation_steps();
    let composed = if used == 0 || whole || revised || format::reaches_back(&rest.join(" ")) {
        compose_dictation(raw, to, (circuit, now_ms), factories)
    } else {
        finish_blocks(blocks, rest, to, (circuit, now_ms), factories)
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
