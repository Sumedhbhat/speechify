use crate::context::{Category, Target};
use crate::store::{Clock, Dictation};

pub struct Request<'a> {
    pub audio: &'a [f32],
    pub target: Target,
    pub command: bool,
    pub selection: &'a str,
    pub clock: Clock,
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
