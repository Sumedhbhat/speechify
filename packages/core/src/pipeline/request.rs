use crate::context::{Category, Target};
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
struct RequestMetadata {
    created_at: i64,
    offset_min: i32,
    app: String,
    process: String,
    title: String,
    command: bool,
    duration_ms: u32,
}

pub(super) fn request_record(trace: &Trace) -> crate::Result<Dictation> {
    let metadata: RequestMetadata = trace.metadata()?;
    Ok(Dictation {
        created_at: metadata.created_at,
        offset_min: metadata.offset_min,
        app: metadata.app,
        process: metadata.process,
        title: metadata.title,
        command: metadata.command,
        duration_ms: metadata.duration_ms,
        ..Dictation::default()
    })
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
