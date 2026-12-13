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

pub struct Entered {
    _span: tracing::span::EnteredSpan,
    _recording: tracing::dispatcher::DefaultGuard,
}

impl Trace {
    pub fn new() -> Trace {
        let open = || tracing::info_span!(parent: None, "dictation");
        let root = tracing::dispatcher::with_default(recorder::dispatch(), open);
        let log = Log::default();
        recorder::attach(&root, &log);
        Trace {
            root,
            began: Instant::now(),
            log,
        }
    }

    pub fn enter(&self) -> Entered {
        let recording = tracing::dispatcher::set_default(recorder::dispatch());
        Entered {
            _span: self.root.clone().entered(),
            _recording: recording,
        }
    }

    pub fn child(&self, of: Stage) -> tracing::Span {
        let _inside = self.enter();
        stage(of)
    }

    pub fn latest(&self, of: Stage) -> Option<Duration> {
        self.log.latest(of)
    }

    pub fn spans(&self) -> Vec<Span> {
        self.log.read(|closed| {
            let (ordered, released) = order(closed, self.began);
            let mut chunks: HashMap<Stage, u32> = HashMap::new();
            let mut spans = Vec::new();
            for span in ordered {
                let Some(stage) = span.stage else { continue };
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
        })
    }

    pub fn steps(&self) -> Vec<StepSpan> {
        self.log.read(|closed| {
            let (ordered, released) = order(closed, self.began);
            let steps = ordered.into_iter().filter(|span| span.name == "step");
            steps
                .map(|span| StepSpan {
                    at_ms: offset_ms(span.start, released),
                    us: span.took.as_micros().min(u32::MAX as u128) as u32,
                    stage: span.fields.stage.clone(),
                    step: span.fields.step.clone(),
                    changed: span.fields.changed,
                    before: span.fields.before.clone(),
                    after: span.fields.after.clone(),
                })
                .collect()
        })
    }
}

fn order(closed: &[Closed], began: Instant) -> (Vec<&Closed>, Instant) {
    let mut ordered: Vec<&Closed> = closed.iter().collect();
    ordered.sort_by_key(|span| span.start);
    let processing = [Stage::Stop, Stage::Load, Stage::Speech];
    let released = ordered
        .iter()
        .find(|span| span.stage.is_some_and(|stage| processing.contains(&stage)));
    let released = released.map_or(began, |span| span.start);
    (ordered, released)
}

fn offset_ms(start: Instant, released: Instant) -> i64 {
    match start.checked_duration_since(released) {
        Some(after) => after.as_millis() as i64,
        None => -(released.duration_since(start).as_millis() as i64),
    }
}

pub fn stage(of: Stage) -> tracing::Span {
    if !recorder::active() {
        return tracing::Span::none();
    }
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
    if !recorder::active() {
        return tracing::Span::none();
    }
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
