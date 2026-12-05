use super::command::rewrite_selection;
use super::compose::{compose_part, Destination};
use super::live::{finish_blocks, Draft};
use super::request::{paste_form, Outcome, Request};
use super::text::{dictation_steps, Part};
use crate::asr::{Hint, Recognizer};
use crate::context::categorize;
use crate::llm::Rewriter;
use crate::services::RewriteCircuit;
use crate::settings::Settings;
use crate::store::{Dictation, Store};
use crate::trace::{Stage, Timed};
use crate::{audio, format, Result};
use std::time::Instant;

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
    let started = Instant::now();
    let vocabulary = store.vocabulary();
    let hint = Hint {
        language: &settings.speech.language,
        vocabulary: &vocabulary,
        previous: "",
    };
    let finished = draft.live.finish(request.audio, recognizer, &hint);
    draft.mark(Timed::since(Stage::Speech, started));
    let Some(heard) = finished? else { return Ok(Outcome::Silent) };
    let raw = heard.raw;
    let asr_ms = started.elapsed().as_millis() as u32;
    if raw.is_empty() {
        return Ok(Outcome::Nothing);
    }
    let category = categorize(&request.target, &store.rules());
    let mut record = Dictation {
        created_at: request.clock.now,
        offset_min: request.clock.offset_min,
        app: request.target.app.clone(),
        process: request.target.process.clone(),
        title: request.target.title.clone(),
        category,
        command: request.command,
        duration_ms: (request.audio.len() as u64 * 1000 / audio::RATE as u64) as u32,
        speech_ms: heard.speech_ms as u32,
        raw: raw.clone(),
        heard: heard.heard,
        speech_model: recognizer.name().to_string(),
        asr_ms,
        ..Dictation::default()
    };
    let mut press_enter = false;
    if request.command {
        rewrite_selection(request.selection, &mut record, &vocabulary, rewriter, draft)?;
    } else {
        let to = Destination {
            target: &request.target,
            category,
            settings,
            store,
            rewriter,
        };
        if draft.cleaning() {
            let waited = Instant::now();
            draft.settle(&to, (&mut *circuit, now_ms));
            draft.mark(Timed::since(Stage::Settle, waited));
        }
        let cleaning = Instant::now();
        let blocks = std::mem::take(&mut draft.blocks);
        let (used, whole) = (draft.used, draft.whole);
        let rest = &heard.parts[used.min(heard.parts.len())..];
        let factories = dictation_steps();
        let piece = if used == 0 || whole || heard.revised || format::reaches_back(&rest.join(" ")) {
            compose_part(&raw, &to, (circuit, now_ms), (Part::Whole, ""), factories, true)
        } else {
            finish_blocks(blocks, rest, &to, (circuit, now_ms), factories)
        };
        draft.note(piece.asked, piece.steps);
        draft.mark(Timed::since(Stage::Cleanup, cleaning));
        let Some(composed) = piece.composed else {
            return Ok(Outcome::Nothing);
        };
        record.text = composed.text;
        record.rewritten = composed.rewritten;
        record.rewrite_ms = composed.rewrite_ms;
        record.fixes = composed.fixes;
        press_enter = composed.press_enter;
    }
    if record.rewritten {
        record.rewrite_model = rewriter.map(|r| r.model().to_string()).unwrap_or_default();
    }
    record.words = record.text.split_whitespace().count() as u32;
    record.total_ms = started.elapsed().as_millis() as u32;
    record.trace = draft.trace(started);
    record.steps = draft.steps(started);
    let paste = if request.command { record.text.clone() } else { paste_form(&record.text, category) };
    Ok(Outcome::Text {
        paste,
        record: Box::new(record),
        press_enter,
    })
}
