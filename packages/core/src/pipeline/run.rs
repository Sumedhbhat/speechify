use super::command::rewrite_selection;
use super::compose::{compose_dictation, Destination};
use super::live::{finish_blocks, Draft};
use super::recognize::Transcript;
use super::request::{paste_form, request_record, Outcome, Request};
use super::text::{dictation_steps, Composed};
use crate::asr::{Hint, Recognizer};
use crate::context::categorize;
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
    let (vocabulary, finished) = hear(request, draft, settings, store, recognizer);
    let Some(heard) = finished? else { return Ok(Outcome::Silent) };
    let raw = heard.raw;
    if raw.is_empty() {
        return Ok(Outcome::Nothing);
    }
    let category = categorize(&request.target, &store.rules());
    let mut record = Dictation {
        category,
        speech_ms: heard.speech_ms as u32,
        raw: raw.clone(),
        heard: heard.heard,
        speech_model: recognizer.name().to_string(),
        ..request_record(draft.trace())?
    };
    let mut press_enter = false;
    if request.command {
        rewrite_selection(request.selection, &mut record, &vocabulary, rewriter)?;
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
        let Some(composed) = clean_up(draft, (&raw, &heard.parts, heard.revised), &to, (circuit, now_ms)) else {
            return Ok(Outcome::Nothing);
        };
        record.text = composed.text;
        record.rewritten = composed.rewritten;
        record.fixes = composed.fixes;
        press_enter = composed.press_enter;
    }
    if record.rewritten {
        record.rewrite_model = rewriter.map(|r| r.model().to_string()).unwrap_or_default();
    }
    record.words = record.text.split_whitespace().count() as u32;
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
    )
)]
fn hear(
    request: &Request,
    draft: &mut Draft,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
) -> (Vec<String>, Result<Option<Transcript>>) {
    let vocabulary = store.vocabulary();
    let hint = Hint {
        language: &settings.speech.language,
        vocabulary: &vocabulary,
        previous: "",
    };
    let finished = draft.live.finish(request.audio, recognizer, &hint);
    (vocabulary, finished)
}

#[tracing::instrument(name = "cleanup", skip_all)]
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
    if used == 0 || whole || revised || format::reaches_back(&rest.join(" ")) {
        compose_dictation(raw, to, (circuit, now_ms), factories)
    } else {
        finish_blocks(blocks, rest, to, (circuit, now_ms), factories)
    }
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
