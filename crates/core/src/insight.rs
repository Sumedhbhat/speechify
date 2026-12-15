use serde::Serialize;
use std::time::Instant;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Subscriber, info_span};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;
use ts_rs::TS;

const DICTATION: &str = "dictation";
const FINISH: &str = "finish";
const STAGE: &str = "stage";
const PASTE: &str = "paste";
const POLISH: &str = "polish";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Timing {
    pub speech_ms: u32,
    pub cleanup_ms: u32,
    pub polish_ms: u32,
    pub paste_ms: u32,
    pub total_ms: u32,
}

pub fn dictation_span() -> tracing::Span {
    info_span!(DICTATION)
}

pub fn finish_span() -> tracing::Span {
    info_span!(FINISH)
}

pub fn stage_span(stage: &'static str) -> tracing::Span {
    info_span!(STAGE, stage)
}

pub fn paste_span() -> tracing::Span {
    info_span!(PASTE)
}

pub struct Timings<F> {
    report: F,
}

impl<F: Fn(Timing) + Send + Sync + 'static> Timings<F> {
    pub fn new(report: F) -> Timings<F> {
        Timings { report }
    }
}

struct Started(Instant);

struct StageName(String);

#[derive(Default)]
struct Collected {
    timing: Timing,
    delivered: bool,
}

#[derive(Default)]
struct StageVisitor(Option<String>);

impl Visit for StageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == STAGE {
            self.0 = Some(value.to_string());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == STAGE {
            self.0 = Some(format!("{value:?}"));
        }
    }
}

impl<S, F> Layer<S> for Timings<F>
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
    F: Fn(Timing) + Send + Sync + 'static,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else { return };
        let mut extensions = span.extensions_mut();
        extensions.insert(Started(Instant::now()));
        if span.name() == DICTATION {
            extensions.insert(Collected::default());
        }
        let mut visitor = StageVisitor::default();
        attributes.record(&mut visitor);
        if let Some(stage) = visitor.0 {
            extensions.insert(StageName(stage));
        }
    }

    fn on_close(&self, id: Id, context: Context<'_, S>) {
        let Some(span) = context.span(&id) else { return };
        let extensions = span.extensions();
        let millis = extensions.get::<Started>().map_or(0, |started| {
            u32::try_from(started.0.elapsed().as_millis()).unwrap_or(u32::MAX)
        });
        if span.name() == DICTATION {
            drop(extensions);
            let collected = span.extensions_mut().remove::<Collected>();
            if let Some(Collected {
                mut timing,
                delivered: true,
            }) = collected
            {
                timing.total_ms = timing.speech_ms + timing.cleanup_ms + timing.polish_ms + timing.paste_ms;
                (self.report)(timing);
            }
            return;
        }
        let polish = extensions.get::<StageName>().is_some_and(|stage| stage.0 == POLISH);
        let Some(dictation) = span.scope().skip(1).find(|parent| parent.name() == DICTATION) else { return };
        let mut parent = dictation.extensions_mut();
        let Some(collected) = parent.get_mut::<Collected>() else { return };
        let timing = &mut collected.timing;
        match span.name() {
            FINISH => {
                timing.speech_ms += millis;
                collected.delivered = true;
            }
            STAGE if polish => timing.polish_ms += millis,
            STAGE => timing.cleanup_ms += millis,
            PASTE => timing.paste_ms += millis,
            _ => {}
        }
    }
}
