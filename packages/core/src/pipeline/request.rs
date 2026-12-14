use crate::context::{Category, Target};
use crate::llm::Rewriter;
use crate::store::{Clock, Dictation};
use crate::trace::Trace;

pub struct Request<'a> {
    pub audio: &'a [f32],
    pub target: Target,
    pub command: bool,
    pub selection: &'a str,
    pub clock: Clock,
}

#[derive(serde::Deserialize)]
struct Recorded {
    created_at: i64,
    offset_min: i32,
    app: String,
    process: String,
    title: String,
    category: Category,
    command: bool,
    duration_ms: u32,
    speech_ms: u32,
    speech_model: String,
    words: u32,
    rewritten: bool,
    #[serde(default)]
    rewrite_model: String,
    #[serde(default)]
    fixes: u32,
}

pub(super) fn recorded(trace: &Trace) -> crate::Result<Dictation> {
    let recorded: Recorded = trace.metadata()?;
    Ok(Dictation {
        created_at: recorded.created_at,
        offset_min: recorded.offset_min,
        app: recorded.app,
        process: recorded.process,
        title: recorded.title,
        category: recorded.category,
        command: recorded.command,
        duration_ms: recorded.duration_ms,
        speech_ms: recorded.speech_ms,
        speech_model: recorded.speech_model,
        words: recorded.words,
        rewritten: recorded.rewritten,
        rewrite_model: recorded.rewrite_model,
        fixes: recorded.fixes,
        ..Dictation::default()
    })
}

pub(super) fn record_cleanup(text: &str, rewritten: bool, rewriter: Option<&dyn Rewriter>) {
    let span = tracing::Span::current();
    span.record("dictation.words", text.split_whitespace().count());
    span.record("dictation.rewritten", rewritten);
    if let (true, Some(rewriter)) = (rewritten, rewriter) {
        span.record("dictation.rewrite_model", rewriter.model());
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Text {
        paste: String,
        record: Box<Dictation>,
        press_enter: bool,
    },
    Silent,
    Nothing,
}

pub(crate) fn paste_form(text: &str, category: Category) -> String {
    if text.is_empty() || category.literal() || text.contains('\n') {
        text.to_string()
    } else {
        format!("{text} ")
    }
}
