mod recorder;

use recorder::{Closed, Log};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tracing::field::Empty;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    #[default]
    Stop,
    Load,
    Speech,
    Settle,
    Cleanup,
    Paste,
    Detect,
    Scan,
    Piece,
    Feed,
    Model,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ModelTime {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_tokens: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Detail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chunk: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Span {
    pub stage: Stage,
    pub at_ms: i64,
    pub ms: u32,
    #[serde(flatten)]
    pub detail: Detail,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timed {
    pub stage: Stage,
    pub start: Instant,
    pub took: Duration,
    pub detail: Detail,
}

impl Timed {
    pub fn since(stage: Stage, start: Instant) -> Timed {
        Timed {
            stage,
            start,
            took: start.elapsed(),
            detail: Detail::default(),
        }
    }

    pub fn with(mut self, detail: Detail) -> Timed {
        self.detail = detail;
        self
    }

    pub fn at(&self, released: Instant) -> Span {
        let at_ms = match self.start.checked_duration_since(released) {
            Some(after) => after.as_millis() as i64,
            None => -(released.duration_since(self.start).as_millis() as i64),
        };
        Span {
            stage: self.stage,
            at_ms,
            ms: self.took.as_millis().min(u32::MAX as u128) as u32,
            detail: self.detail,
        }
    }
}

pub fn spans(timed: &[Timed], released: Instant) -> Vec<Span> {
    let mut spans: Vec<Span> = timed.iter().map(|t| t.at(released)).collect();
    spans.sort_by_key(|span| span.at_ms);
    spans
}

impl Stage {
    fn named(name: &str) -> Option<Stage> {
        serde_json::from_value(serde_json::Value::from(name)).ok()
    }
}

#[derive(Debug, Clone)]
pub struct Trace {
    root: tracing::Span,
    began: Instant,
    log: Log,
}

impl Default for Trace {
    fn default() -> Trace {
        Trace::new()
    }
}

impl Trace {
    pub fn new() -> Trace {
        recorder::install();
        let root = tracing::info_span!(parent: None, "dictation");
        let log = Log::default();
        recorder::attach(&root, &log);
        Trace {
            root,
            began: Instant::now(),
            log,
        }
    }

    pub fn enter(&self) -> tracing::span::EnteredSpan {
        self.root.clone().entered()
    }

    pub fn child(&self, of: Stage) -> tracing::Span {
        self.root.in_scope(|| stage(of))
    }

    pub fn latest(&self, of: Stage) -> Option<Duration> {
        let closed = self.log.closed();
        closed
            .iter()
            .rev()
            .find(|span| Stage::named(span.name) == Some(of))
            .map(|span| span.took)
    }

    pub fn spans(&self) -> Vec<Span> {
        let (closed, released) = self.ordered();
        let mut chunks: HashMap<Stage, u32> = HashMap::new();
        let mut spans = Vec::new();
        for span in &closed {
            let Some(stage) = Stage::named(span.name) else { continue };
            let chunk = chunks.entry(stage).or_default();
            let fields = &span.fields;
            spans.push(Span {
                stage,
                at_ms: offset_ms(span.start, released),
                ms: span.took.as_millis().min(u32::MAX as u128) as u32,
                detail: Detail {
                    chunk: Some(*chunk),
                    model: fields.answered.then_some(fields.model),
                    ..fields.detail
                },
            });
            *chunk += 1;
        }
        spans
    }

    pub fn steps(&self) -> Vec<StepSpan> {
        let (closed, released) = self.ordered();
        let steps = closed.into_iter().filter(|span| span.name == "step");
        steps
            .map(|span| StepSpan {
                at_ms: offset_ms(span.start, released),
                us: span.took.as_micros().min(u32::MAX as u128) as u32,
                stage: span.fields.stage,
                step: span.fields.step,
                changed: span.fields.changed,
                before: span.fields.before,
                after: span.fields.after,
            })
            .collect()
    }

    fn ordered(&self) -> (Vec<Closed>, Instant) {
        let mut closed = self.log.closed();
        closed.sort_by_key(|span| span.start);
        let processing = ["stop", "load", "speech"];
        let released = closed.iter().find(|span| processing.contains(&span.name));
        let released = released.map_or(self.began, |span| span.start);
        (closed, released)
    }
}

fn offset_ms(start: Instant, released: Instant) -> i64 {
    match start.checked_duration_since(released) {
        Some(after) => after.as_millis() as i64,
        None => -(released.duration_since(start).as_millis() as i64),
    }
}

pub fn stage(of: Stage) -> tracing::Span {
    macro_rules! open {
        ($name:literal) => {
            tracing::info_span!(
                $name,
                audio_ms = Empty,
                words = Empty,
                model_answered = Empty,
                model_load_ms = Empty,
                model_prompt_ms = Empty,
                model_answer_ms = Empty,
                model_prompt_tokens = Empty,
                model_answer_tokens = Empty
            )
        };
    }
    match of {
        Stage::Stop => open!("stop"),
        Stage::Load => open!("load"),
        Stage::Speech => open!("speech"),
        Stage::Settle => open!("settle"),
        Stage::Cleanup => open!("cleanup"),
        Stage::Paste => open!("paste"),
        Stage::Detect => open!("detect"),
        Stage::Scan => open!("scan"),
        Stage::Piece => open!("piece"),
        Stage::Feed => open!("feed"),
        Stage::Model => open!("model"),
    }
}

pub fn detail(span: &tracing::Span, detail: Detail) {
    let numbers = [("audio_ms", detail.audio_ms), ("words", detail.words)];
    let model = detail.model.unwrap_or_default();
    let timed = [
        ("model_load_ms", model.load_ms),
        ("model_prompt_ms", model.prompt_ms),
        ("model_answer_ms", model.answer_ms),
        ("model_prompt_tokens", model.prompt_tokens),
        ("model_answer_tokens", model.answer_tokens),
    ];
    if detail.model.is_some() {
        span.record("model_answered", true);
    }
    for (name, value) in numbers.into_iter().chain(timed) {
        if let Some(value) = value {
            span.record(name, value);
        }
    }
}

pub fn ask_model<T>(
    spoken: &str,
    ask: impl FnOnce() -> crate::Result<(T, ModelTime)>,
) -> crate::Result<(T, ModelTime)> {
    let span = stage(Stage::Model).entered();
    let answer = ask();
    let model = answer.as_ref().ok().map(|(_, model)| *model);
    detail(
        &span,
        Detail {
            words: words(spoken),
            model,
            ..Detail::default()
        },
    );
    answer
}

pub fn step(of: &'static str, name: &'static str) -> tracing::Span {
    tracing::info_span!("step", stage = %of, step = %name, changed = Empty, before = Empty, after = Empty)
}

pub fn changed(span: &tracing::Span, changed: bool, before: &str, after: &str) {
    span.record("changed", changed);
    if changed {
        span.record("before", tracing::field::display(before));
        span.record("after", tracing::field::display(after));
    }
}

pub fn words(text: &str) -> Option<u32> {
    Some(text.split_whitespace().count() as u32)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepSpan {
    pub stage: String,
    pub step: String,
    pub at_ms: i64,
    pub us: u32,
    #[serde(default)]
    pub changed: bool,
    pub before: String,
    pub after: String,
}
