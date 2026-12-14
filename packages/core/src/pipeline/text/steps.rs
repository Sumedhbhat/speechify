use super::{language_model, TextContext};
use crate::format;
use crate::services::Services;
use crate::settings::{Cleanup, Style};
use crate::trace;
use regex::Regex;
use std::sync::LazyLock;

pub(crate) static ENTER_COMMAND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(^|[\s,.;:]+)press enter[\s.!]*$").unwrap());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum CleanStep {
    PressEnter = 100,
    Restart = Self::PressEnter as u16 + 100,
    Collapse = Self::Restart as u16 + 100,
    Fillers = Self::Collapse as u16 + 100,
    Backtrack = Self::Fillers as u16 + 100,
    Spoken = Self::Backtrack as u16 + 100,
    Numbers = Self::Spoken as u16 + 100,
    Lists = Self::Numbers as u16 + 100,
    LanguageModel = Self::Lists as u16 + 100,
    Regroup = Self::LanguageModel as u16 + 100,
    Spelling = Self::Regroup as u16 + 100,
    Replacements = Self::Spelling as u16 + 100,
    Tidy = Self::Replacements as u16 + 100,
    Style = Self::Tidy as u16 + 100,
    JoinedStyle = Self::Style as u16 + 100,
}

impl CleanStep {
    pub fn priority(self) -> u16 {
        self as u16
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::PressEnter => "press_enter",
            Self::Restart => "restart",
            Self::Collapse => "collapse",
            Self::Fillers => "fillers",
            Self::Backtrack => "backtrack",
            Self::Spoken => "spoken",
            Self::Numbers => "numbers",
            Self::Lists => "lists",
            Self::LanguageModel => "language_model",
            Self::Regroup => "regroup",
            Self::Spelling => "spelling",
            Self::Replacements => "replacements",
            Self::Tidy => "tidy",
            Self::Style => "style",
            Self::JoinedStyle => "joined_style",
        }
    }

    pub fn apply(self, text: String, context: &mut TextContext, services: &Services) -> String {
        if context.spoken.is_empty() || context.discarded {
            return text;
        }
        self.run(text, context, services)
    }

    #[tracing::instrument(
        name = "step",
        skip_all,
        fields(stage = %"text", step = %self.name(), changed, before, after)
    )]
    fn run(self, text: String, context: &mut TextContext, services: &Services) -> String {
        let before = trace::recording().then(|| text.clone());
        let after = self.transform(text, context, services);
        if let Some(before) = before {
            trace::changed(before != after, &before, &after);
        }
        after
    }

    fn transform(self, text: String, context: &mut TextContext, services: &Services) -> String {
        let settings = &services.settings;
        let raw = !context.rewritten && settings.rewrite.level == Cleanup::None;
        match self {
            Self::PressEnter => {
                if !context.last() || !settings.press_enter || !ENTER_COMMAND.is_match(&text) {
                    return text;
                }
                let text = ENTER_COMMAND.replace(&text, "").trim().to_string();
                context.press_enter = true;
                context.hear(&text);
                text
            }
            Self::LanguageModel => language_model::rewrite(text, context, services),
            Self::Replacements => {
                let (text, fired) = format::apply_replacements(&text, &services.vocabulary.rules.replacements);
                context.edits.replacements += fired.len() as u32;
                context.fired.extend(fired);
                text
            }
            Self::JoinedStyle if !context.literal() => {
                format::apply_style(&text, context.category.style(&settings.styles))
            }
            Self::JoinedStyle => text,
            _ if context.literal() || raw => text,
            Self::Restart => {
                let text = format::restart::apply(&text, &mut context.edits);
                context.correct(&text);
                text
            }
            Self::Collapse => format::tidy::collapse(&text),
            Self::Fillers => format::fillers::remove(&text, &mut context.edits),
            Self::Backtrack => format::backtrack::apply(&text, &mut context.edits),
            Self::Spoken => format::spoken::apply(&text),
            Self::Numbers => format::numbers::apply(&text, settings.numbers, &mut context.edits),
            Self::Lists => format::lists::apply(&text, &mut context.edits),
            Self::Regroup => format::numbers::regroup(&text, settings.numbers),
            Self::Spelling => format::spelling::apply(&text, settings.spelling, &mut context.edits),
            Self::Tidy => format::tidy::tidy(&text),
            Self::Style => {
                let style = if context.dictation() { context.category.style(&settings.styles) } else { Style::Formal };
                format::apply_style(&text, style)
            }
        }
    }
}
