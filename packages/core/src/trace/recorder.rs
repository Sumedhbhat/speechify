use super::{Detail, ModelTime};
use std::fmt::Debug;
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::Interest;
use tracing::{Metadata, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::{LookupSpan, Registry};

#[derive(Debug, Clone, Default)]
pub(super) struct Fields {
    pub(super) detail: Detail,
    pub(super) answered: bool,
    pub(super) model: ModelTime,
    pub(super) stage: String,
    pub(super) step: String,
    pub(super) changed: bool,
    pub(super) before: String,
    pub(super) after: String,
}

impl Visit for Fields {
    fn record_u64(&mut self, field: &Field, value: u64) {
        let value = Some(u32::try_from(value).unwrap_or(u32::MAX));
        match field.name() {
            "audio_ms" => self.detail.audio_ms = value,
            "words" => self.detail.words = value,
            "model_load_ms" => self.model.load_ms = value,
            "model_prompt_ms" => self.model.prompt_ms = value,
            "model_answer_ms" => self.model.answer_ms = value,
            "model_prompt_tokens" => self.model.prompt_tokens = value,
            _ => self.model.answer_tokens = value,
        }
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        match field.name() {
            "changed" => self.changed = value,
            _ => self.answered = value,
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let text = format!("{value:?}");
        match field.name() {
            "stage" => self.stage = text,
            "step" => self.step = text,
            "before" => self.before = text,
            _ => self.after = text,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Closed {
    pub(super) name: &'static str,
    pub(super) start: Instant,
    pub(super) took: Duration,
    pub(super) fields: Fields,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Log(Arc<Mutex<Vec<Closed>>>);

impl Log {
    pub(super) fn closed(&self) -> Vec<Closed> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn push(&self, closed: Closed) {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(closed);
    }
}

struct Opened {
    start: Instant,
    fields: Fields,
}

struct Recorder;

fn ours(metadata: &Metadata) -> bool {
    metadata.is_span() && metadata.target().starts_with("speechify")
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Recorder {
    fn register_callsite(&self, metadata: &'static Metadata<'static>) -> Interest {
        if ours(metadata) {
            Interest::always()
        } else {
            Interest::never()
        }
    }

    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let mut fields = Fields::default();
        attributes.record(&mut fields);
        let span = context.span(id).expect("a span that just opened");
        span.extensions_mut().insert(Opened {
            start: Instant::now(),
            fields,
        });
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, context: Context<'_, S>) {
        let span = context.span(id).expect("an open span");
        let mut extensions = span.extensions_mut();
        values.record(&mut extensions.get_mut::<Opened>().expect("an opened span").fields);
    }

    fn on_close(&self, id: Id, context: Context<'_, S>) {
        let span = context.span(&id).expect("a closing span");
        let opened = span.extensions_mut().remove::<Opened>().expect("an opened span");
        let log = span
            .scope()
            .find_map(|within| within.extensions().get::<Log>().cloned());
        if let Some(log) = log {
            log.push(Closed {
                name: span.name(),
                start: opened.start,
                took: opened.start.elapsed(),
                fields: opened.fields,
            });
        }
    }
}

pub(super) fn install() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let _ = tracing::subscriber::set_global_default(Registry::default().with(Recorder));
    });
}

pub(super) fn attach(root: &tracing::Span, log: &Log) {
    root.with_subscriber(|(id, dispatch)| {
        if let Some(span) = dispatch
            .downcast_ref::<Registry>()
            .and_then(|registry| registry.span(id))
        {
            span.extensions_mut().insert(log.clone());
        }
    });
}
