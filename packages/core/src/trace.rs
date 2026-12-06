use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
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
