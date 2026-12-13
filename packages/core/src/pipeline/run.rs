use super::command::rewrite_selection;
use super::compose::Destination;
use super::live::Draft;
use super::recognize::Transcript;
use super::request::{Outcome, Request};
use crate::asr::{Hint, Recognizer};
use crate::context::{categorize, Category};
use crate::llm::Rewriter;
use crate::services::RewriteCircuit;
use crate::settings::Settings;
use crate::store::{Dictation, Store};
use crate::{audio, Result};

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
    circuit: (&mut RewriteCircuit, u64),
) -> Result<Outcome> {
    let _trace = draft.trace().enter();
    let (vocabulary, category, finished) = hear(request, draft, settings, store, recognizer)?;
    let Some(heard) = finished else { return Ok(Outcome::Silent) };
    if heard.raw.is_empty() {
        return Ok(Outcome::Nothing);
    }
    let composed = if request.command {
        rewrite_selection(request.selection, &heard.raw, &vocabulary, rewriter)?
    } else {
        let to = Destination {
            target: &request.target,
            category,
            settings,
            store,
            rewriter,
        };
        let Some(composed) = draft.compose(&heard, &to, circuit) else { return Ok(Outcome::Nothing) };
        composed
    };
    let record = Dictation::from_trace(draft.trace(), heard, composed.text)?;
    Ok(record.into_outcome(composed.press_enter))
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
) -> Result<(Vec<String>, Category, Option<Transcript>)> {
    let span = tracing::Span::current();
    let category = categorize(&request.target, &store.rules());
    span.record("dictation.category", category.name().as_str());
    let vocabulary = store.vocabulary();
    let hint = Hint {
        language: &settings.speech.language,
        vocabulary: &vocabulary,
        previous: "",
    };
    let finished = draft.live.finish(request.audio, recognizer, &hint)?;
    if let Some(transcript) = &finished {
        span.record("dictation.speech_ms", transcript.speech_ms);
    }
    Ok((vocabulary, category, finished))
}
