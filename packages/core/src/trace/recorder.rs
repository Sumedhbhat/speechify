use super::{Detail, ModelTime, Stage};
use serde_json::Value;
use std::fmt::Debug;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::NoSubscriber;
use tracing::{Dispatch, Metadata, Subscriber};
use tracing_subscriber::layer::{Context, Layer, Layered, SubscriberExt};
use tracing_subscriber::registry::{LookupSpan, Registry};

#[derive(Debug, Clone, Default)]
pub(super) struct Fields {
    pub(super) metadata: Vec<(&'static str, Value)>,
    pub(super) detail: Detail,
    pub(super) answered: bool,
    pub(super) model: ModelTime,
    pub(super) stage: String,
    pub(super) step: String,
    pub(super) changed: bool,
    pub(super) before: String,
    pub(super) after: String,
}

impl Fields {
    fn metadata(&mut self, field: &Field, value: impl Into<Value>) {
        if let Some(key) = field.name().strip_prefix("dictation.") {
            self.metadata.push((key, value.into()));
        }
    }
}

impl Visit for Fields {
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.metadata(field, value);
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.metadata(field, value);
    }

    fn record_u64(&mut self, field: &Field, number: u64) {
        let value = Some(u32::try_from(number).unwrap_or(u32::MAX));
        match field.name() {
            "audio_ms" => self.detail.audio_ms = value,
            "words" => self.detail.words = value,
            "model_load_ms" => self.model.load_ms = value,
            "model_prompt_ms" => self.model.prompt_ms = value,
            "model_answer_ms" => self.model.answer_ms = value,
            "model_prompt_tokens" => self.model.prompt_tokens = value,
            "model_answer_tokens" => self.model.answer_tokens = value,
            _ => self.metadata(field, number),
        }
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        match field.name() {
            "changed" => self.changed = value,
            "model_answered" => self.answered = value,
            _ => self.metadata(field, value),
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let text = format!("{value:?}");
        match field.name() {
            "stage" => self.stage = text,
            "step" => self.step = text,
            "before" => self.before = text,
            "after" => self.after = text,
            _ => self.metadata(field, text),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Closed {
    pub(super) stage: Option<Stage>,
    pub(super) name: &'static str,
    pub(super) start: Instant,
    pub(super) took: Duration,
    pub(super) fields: Fields,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Log(Arc<Mutex<Vec<Closed>>>);

impl Log {
    fn lock(&self) -> MutexGuard<'_, Vec<Closed>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn read<T>(&self, read: impl FnOnce(&[Closed]) -> T) -> T {
        read(&self.lock())
    }

    pub(super) fn latest(&self, of: Stage) -> Option<Duration> {
        self.lock()
            .iter()
            .rev()
            .find(|span| span.stage == Some(of))
            .map(|span| span.took)
    }

    fn push(&self, closed: Closed) {
        self.lock().push(closed);
    }
}

struct Opened {
    start: Instant,
    fields: Fields,
}

struct Recorder;

type Recording = Layered<Recorder, Registry>;

static IDLE: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::default()));

static DISPATCH: LazyLock<Dispatch> = LazyLock::new(|| {
    LazyLock::force(&IDLE);
    Dispatch::new(Registry::default().with(Recorder))
});

fn ours(metadata: &Metadata) -> bool {
    metadata.is_span() && metadata.target().starts_with("speechify")
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Recorder {
    fn enabled(&self, metadata: &Metadata<'_>, _: Context<'_, S>) -> bool {
        ours(metadata)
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
                stage: Stage::named(span.name()),
                name: span.name(),
                start: opened.start,
                took: opened.start.elapsed(),
                fields: opened.fields,
            });
        }
    }
}

pub(super) fn dispatch() -> &'static Dispatch {
    &DISPATCH
}

pub(super) fn active() -> bool {
    tracing::dispatcher::get_default(|current| current.is::<Recording>())
}

pub(super) fn attach(root: &tracing::Span, log: &Log) {
    let registry = DISPATCH.downcast_ref::<Registry>().expect("the recorder's registry");
    let span = root.id().and_then(|id| registry.span(&id)).expect("an open root span");
    span.extensions_mut().insert(log.clone());
}
