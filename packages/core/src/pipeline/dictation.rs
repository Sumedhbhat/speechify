use super::recognize::Transcript;
use super::request::{paste_form, Outcome};
use crate::context::Category;
use crate::llm::Rewriter;
use crate::store::Dictation;
use crate::trace::{Span, Stage, Trace};
use crate::Result;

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

pub(super) fn record_cleanup(text: &str, rewritten: bool, rewriter: Option<&dyn Rewriter>) {
    let span = tracing::Span::current();
    span.record("dictation.words", text.split_whitespace().count());
    span.record("dictation.rewritten", rewritten);
    if let (true, Some(rewriter)) = (rewritten, rewriter) {
        span.record("dictation.rewrite_model", rewriter.model());
    }
}

impl Dictation {
    pub(super) fn from_trace(trace: &Trace, heard: Transcript, text: String) -> Result<Self> {
        let recorded: Recorded = trace.metadata()?;
        let mut record = Self {
            raw: heard.raw,
            heard: heard.heard,
            text,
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
            ..Self::default()
        };
        record.record_timing(trace);
        Ok(record)
    }

    pub(super) fn into_outcome(self, press_enter: bool) -> Outcome {
        let paste = if self.command { self.text.clone() } else { paste_form(&self.text, self.category) };
        Outcome::Text {
            paste,
            record: Box::new(self),
            press_enter,
        }
    }

    fn record_timing(&mut self, trace: &Trace) {
        self.trace = trace.spans();
        self.steps = trace.steps();
        let last = |stage: Stage| self.trace.iter().rfind(|span| span.stage == stage).copied();
        let speech = last(Stage::Speech).unwrap_or_default();
        let cleanup = last(Stage::Cleanup).unwrap_or_default();
        let end = |span: &Span| span.at_ms + i64::from(span.ms);
        let asked = self.trace.iter().filter(|span| span.stage == Stage::Model);
        let during = |span: &&Span| (cleanup.at_ms..=end(&cleanup)).contains(&span.at_ms);
        let finished = self.trace.iter().map(end).max().unwrap_or_default();
        self.asr_ms = speech.ms;
        self.rewrite_ms = asked.filter(during).map(|span| span.ms).sum();
        self.total_ms = u32::try_from(finished - speech.at_ms).unwrap_or_default();
    }
}
