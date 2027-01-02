use crate::text::POLISH;
use serde::Serialize;
use std::time::Instant;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Event, Subscriber, info_span};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;
use ts_rs::TS;

const DICTATION: &str = "dictation";
const RELEASED: &str = "released";
const INSIGHT: &str = "speechify::insight";
const FINISH: &str = "finish";
const STAGE: &str = "stage";
const PASTE: &str = "paste";
const TARGET: &str = "speechify::timing";

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Timing {
    pub recognition_ms: f64,
    pub cleanup_ms: f64,
    pub polish_ms: f64,
    pub paste_ms: f64,
    pub total_ms: f64,
}

pub fn dictation_span() -> tracing::Span {
    info_span!(target: TARGET, DICTATION)
}

pub fn released_span(dictation: &tracing::Span) -> tracing::Span {
    info_span!(target: TARGET, parent: dictation, RELEASED)
}

pub fn pasted() {
    tracing::info!(target: INSIGHT, "pasted");
}

pub fn finish_span() -> tracing::Span {
    info_span!(target: TARGET, FINISH)
}

pub fn stage_span(stage: &'static str) -> tracing::Span {
    info_span!(target: TARGET, STAGE, stage)
}

pub fn paste_span() -> tracing::Span {
    info_span!(target: TARGET, PASTE)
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

    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}

impl<S, F> Layer<S> for Timings<F>
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
    F: Fn(Timing) + Send + Sync + 'static,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        if attributes.metadata().target() != TARGET {
            return;
        }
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

    fn on_event(&self, event: &Event<'_>, context: Context<'_, S>) {
        if event.metadata().target() != INSIGHT {
            return;
        }
        let Some(span) = context.event_span(event) else { return };
        let Some(dictation) = span.scope().find(|parent| parent.name() == DICTATION) else { return };
        if let Some(collected) = dictation.extensions_mut().get_mut::<Collected>() {
            collected.delivered = true;
        }
    }

    fn on_close(&self, id: Id, context: Context<'_, S>) {
        let Some(span) = context.span(&id) else { return };
        let extensions = span.extensions();
        let millis = extensions
            .get::<Started>()
            .map_or(0.0, |started| started.0.elapsed().as_secs_f64() * 1000.0);
        if span.name() == DICTATION {
            drop(extensions);
            let collected = span.extensions_mut().remove::<Collected>();
            if let Some(Collected {
                timing,
                delivered: true,
            }) = collected
            {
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
            RELEASED => timing.total_ms = millis,
            FINISH => timing.recognition_ms += millis,
            STAGE if polish => timing.polish_ms += millis,
            STAGE => timing.cleanup_ms += millis,
            PASTE => timing.paste_ms += millis,
            _ => {}
        }
    }
}
