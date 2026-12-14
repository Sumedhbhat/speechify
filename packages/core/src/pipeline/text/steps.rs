use super::{language_model, Step};
use crate::format;
use crate::settings::Style;
use regex::Regex;
use std::sync::LazyLock;

pub(super) const BEFORE_MODEL: &[Step] = &[
    PRESS_ENTER,
    RESTART,
    COLLAPSE,
    FILLERS,
    BACKTRACK,
    SPOKEN,
    NUMBERS,
    LISTS,
];
pub(super) const AFTER_MODEL: &[Step] = &[REGROUP, SPELLING, REPLACEMENTS, TIDY, STYLE];

pub(crate) static ENTER_COMMAND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(^|[\s,.;:]+)press enter[\s.!]*$").unwrap());

pub const PRESS_ENTER: Step = Step::new("press_enter", |text, context, services| {
    if !context.last() || !services.settings.press_enter || !ENTER_COMMAND.is_match(&text) {
        return text;
    }
    let text = ENTER_COMMAND.replace(&text, "").trim().to_string();
    context.press_enter = true;
    context.hear(&text);
    text
});

pub const RESTART: Step = Step::formatting("restart", |text, context, _| {
    let text = format::restart::apply(&text, &mut context.edits);
    context.correct(&text);
    text
});

pub const COLLAPSE: Step = Step::formatting("collapse", |text, _, _| format::tidy::collapse(&text));
pub const FILLERS: Step = Step::formatting("fillers", |text, context, _| {
    format::fillers::remove(&text, &mut context.edits)
});
pub const BACKTRACK: Step = Step::formatting("backtrack", |text, context, _| {
    format::backtrack::apply(&text, &mut context.edits)
});
pub const SPOKEN: Step = Step::formatting("spoken", |text, _, _| format::spoken::apply(&text));
pub const NUMBERS: Step = Step::formatting("numbers", |text, context, services| {
    format::numbers::apply(&text, services.settings.numbers, &mut context.edits)
});
pub const LISTS: Step = Step::formatting("lists", |text, context, _| {
    format::lists::apply(&text, &mut context.edits)
});

pub const LANGUAGE_MODEL: Step = Step::new("language_model", language_model::rewrite);

pub const REGROUP: Step = Step::formatting("regroup", |text, _, services| {
    format::numbers::regroup(&text, services.settings.numbers)
});
pub const SPELLING: Step = Step::formatting("spelling", |text, context, services| {
    format::spelling::apply(&text, services.settings.spelling, &mut context.edits)
});
pub const REPLACEMENTS: Step = Step::new("replacements", |text, context, services| {
    let (text, fired) = format::apply_replacements(&text, &services.vocabulary.rules.replacements);
    context.edits.replacements += fired.len() as u32;
    context.fired.extend(fired);
    text
});
pub const TIDY: Step = Step::formatting("tidy", |text, _, _| format::tidy::tidy(&text));
pub const STYLE: Step = Step::formatting("style", |text, context, services| {
    let style = if context.dictation() { context.category.style(&services.settings.styles) } else { Style::Formal };
    format::apply_style(&text, style)
});

pub const JOINED_STYLE: Step = Step::new("joined_style", |text, context, services| {
    if context.literal() {
        return text;
    }
    format::apply_style(&text, context.category.style(&services.settings.styles))
});
