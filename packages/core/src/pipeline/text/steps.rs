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

pub const PRESS_ENTER: Step = Step::Always("press_enter", |text, context, services| {
    if !context.last() || !services.settings.press_enter || !ENTER_COMMAND.is_match(&text) {
        return text;
    }
    let text = ENTER_COMMAND.replace(&text, "").trim().to_string();
    context.press_enter = true;
    context.hear(&text);
    text
});

pub const RESTART: Step = Step::Formatting("restart", |text, context, _| {
    let text = format::restart::apply(&text, &mut context.edits);
    context.correct(&text);
    text
});

pub const COLLAPSE: Step = Step::Formatting("collapse", |text, _, _| format::tidy::collapse(&text));
pub const FILLERS: Step = Step::Formatting("fillers", |text, context, _| {
    format::fillers::remove(&text, &mut context.edits)
});
pub const BACKTRACK: Step = Step::Formatting("backtrack", |text, context, _| {
    format::backtrack::apply(&text, &mut context.edits)
});
pub const SPOKEN: Step = Step::Formatting("spoken", |text, _, _| format::spoken::apply(&text));
pub const NUMBERS: Step = Step::Formatting("numbers", |text, context, services| {
    format::numbers::apply(&text, services.settings.numbers, &mut context.edits)
});
pub const LISTS: Step = Step::Formatting("lists", |text, context, _| {
    format::lists::apply(&text, &mut context.edits)
});

pub const LANGUAGE_MODEL: Step = Step::Always("language_model", language_model::rewrite);

pub const REGROUP: Step = Step::Formatting("regroup", |text, _, services| {
    format::numbers::regroup(&text, services.settings.numbers)
});
pub const SPELLING: Step = Step::Formatting("spelling", |text, context, services| {
    format::spelling::apply(&text, services.settings.spelling, &mut context.edits)
});
pub const REPLACEMENTS: Step = Step::Always("replacements", |text, context, services| {
    let (text, fired) = format::apply_replacements(&text, &services.vocabulary.rules.replacements);
    context.edits.replacements += fired.len() as u32;
    context.fired.extend(fired);
    text
});
pub const TIDY: Step = Step::Formatting("tidy", |text, _, _| format::tidy::tidy(&text));
pub const STYLE: Step = Step::Formatting("style", |text, context, services| {
    let style = if context.dictation() { context.category.style(&services.settings.styles) } else { Style::Formal };
    format::apply_style(&text, style)
});

pub const JOINED_STYLE: Step = Step::Always("joined_style", |text, context, services| {
    if context.literal() {
        return text;
    }
    format::apply_style(&text, context.category.style(&services.settings.styles))
});
