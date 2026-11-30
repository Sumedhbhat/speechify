use crate::context::{Category, Target};
use crate::format::{self, Edits, Options};
use crate::llm::{cleanup_prompt, command_prompt, vet_cleanup_after, vet_command, Brief, Rewriter};
use crate::settings::{Cleanup, Settings, Style};
use crate::store::{Rules as Replacements, Store};
use crate::trace::{self, Detail, Stage, Timed};
use crate::Result;
use regex::Regex;
use std::sync::LazyLock;
use std::time::Instant;

pub(crate) static PRESS_ENTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(^|[\s,.;:]+)press enter[\s.!]*$").unwrap());

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Part {
    /// All of it at once.
    #[default]
    Whole,
    /// A block that `before` precedes. Blocks get formal punctuation here;
    /// the real style is applied once to the joined text, so that a style
    /// that drops a closing full stop does not drop one in the middle.
    /// Only the last block can end in "press enter". `said` counts the
    /// words spoken before it, for the model's minimum length.
    Block { before: String, said: usize, last: bool },
}

#[derive(Debug, Clone)]
pub struct Context {
    pub target: Target,
    pub category: Category,
    pub settings: Settings,
    pub rules: Replacements,
    pub vocabulary: Vec<String>,
    /// Worked examples from the nightly teacher: (heard, ideal).
    pub examples: Vec<(String, String)>,
    pub part: Part,
    pub selection: String,
}

impl Context {
    pub fn gather(store: &Store, settings: &Settings, target: &Target, category: Category, model: bool) -> Context {
        Context {
            target: target.clone(),
            category,
            settings: settings.clone(),
            rules: store.replacement_rules(),
            vocabulary: if model { store.vocabulary() } else { Vec::new() },
            examples: if model { store.examples(category, 3) } else { Vec::new() },
            part: Part::Whole,
            selection: String::new(),
        }
    }

    pub fn whole(&self) -> bool {
        self.part == Part::Whole
    }

    fn before(&self) -> &str {
        match &self.part {
            Part::Whole => "",
            Part::Block { before, .. } => before,
        }
    }

    pub fn options(&self) -> Options<'_> {
        Options {
            style: if self.whole() { self.category.style(&self.settings.styles) } else { Style::Formal },
            spelling: self.settings.spelling,
            numbers: self.settings.numbers,
            replacements: &self.rules.replacements,
            literal: self.category.literal(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Text {
    pub heard: String,
    pub spoken: usize,
    pub text: String,
    pub edits: Edits,
    pub fixes: u32,
    pub fired: Vec<usize>,
    pub press_enter: bool,
    pub rewritten: bool,
    /// Why the language model was not used, if it was meant to be.
    pub fallback: Option<String>,
    pub model_ok: Option<bool>,
    pub rewrite_ms: u32,
    pub asked: Option<Timed>,
}

pub trait CleanupService {
    fn name(&self) -> &str;
    fn clean(&self, text: Text, context: &Context) -> Result<Text>;
}

impl Text {
    pub fn said(&self) -> bool {
        !self.text.is_empty() || self.press_enter
    }
}

pub fn run(services: &[&dyn CleanupService], heard: &str, context: &Context) -> Result<Text> {
    let mut text = Text {
        heard: heard.trim().to_string(),
        text: heard.trim().to_string(),
        spoken: heard.split_whitespace().count(),
        ..Text::default()
    };
    for service in services {
        text = service.clean(text, context)?;
    }
    Ok(text)
}

pub struct Rules;

impl CleanupService for Rules {
    fn name(&self) -> &str {
        "rules"
    }

    fn clean(&self, mut text: Text, context: &Context) -> Result<Text> {
        let settings = &context.settings;
        let last = match context.part {
            Part::Whole => true,
            Part::Block { last, .. } => last,
        };
        if last && settings.press_enter && PRESS_ENTER.is_match(&text.heard) {
            text.heard = PRESS_ENTER.replace(&text.heard, "").trim().to_string();
            text.spoken = text.heard.split_whitespace().count();
            text.press_enter = true;
        }
        if text.heard.is_empty() {
            // "Press enter" alone still presses Enter.
            text.text.clear();
            return Ok(text);
        }
        if settings.rewrite.level == Cleanup::None {
            // Raw mode still honours the user's own dictionary and snippets.
            let (cleaned, fired) = format::apply_replacements(&text.heard, &context.rules.replacements);
            text.fixes = fired.len() as u32;
            text.fired = fired;
            text.text = cleaned;
            return Ok(text);
        }
        let mut restarts = Edits::default();
        if !context.category.literal() {
            text.heard = format::repair_restarts(&text.heard, &mut restarts);
        }
        let mut formatted = format::format(&text.heard, &context.options());
        formatted.edits.backtracks += restarts.backtracks;
        text.fixes = formatted.edits.total();
        text.edits = formatted.edits;
        text.fired = formatted.fired;
        text.text = formatted.text;
        Ok(text)
    }
}

pub struct Model<'a> {
    pub rewriter: &'a dyn Rewriter,
    pub cooling: bool,
}

impl Model<'_> {
    fn wanted(text: &Text, context: &Context) -> bool {
        let rewrite = &context.settings.rewrite;
        let said = match context.part {
            Part::Whole => 0,
            Part::Block { said, .. } => said,
        };
        let spoken = text.spoken + said;
        // A block counts the words before it: the threshold is for the dictation.
        !text.heard.is_empty() && rewrite.enabled && rewrite.level != Cleanup::None && spoken >= rewrite.min_words
    }
}

impl CleanupService for Model<'_> {
    fn name(&self) -> &str {
        "model"
    }

    fn clean(&self, mut text: Text, context: &Context) -> Result<Text> {
        if !Model::wanted(&text, context) {
            return Ok(text);
        }
        if self.cooling {
            text.fallback = Some("Language model temporarily skipped after repeated rewrite failures".into());
            return Ok(text);
        }
        let before = context.before();
        let brief = Brief {
            level: context.settings.rewrite.level,
            style: context.category.style(&context.settings.styles),
            category: context.category,
            spelling: context.settings.spelling,
            numbers: context.settings.numbers,
            target: &context.target,
            vocabulary: &context.vocabulary,
            examples: &context.examples,
            before,
        };
        let (system, user) = cleanup_prompt(&text.heard, &brief);
        let start = Instant::now();
        let answer = self.rewriter.rewrite_timed(&system, &user);
        let took = start.elapsed();
        text.rewrite_ms = took.as_millis() as u32;
        text.asked = Some(Timed {
            stage: Stage::Model,
            start,
            took,
            detail: Detail {
                words: trace::words(&text.heard),
                model: answer.as_ref().ok().map(|(_, time)| *time),
                ..Detail::default()
            },
        });
        let vetted = answer.map(|(answer, _)| vet_cleanup_after(&text.heard, &answer, before));
        text.model_ok = Some(matches!(vetted, Ok(Some(_))));
        match vetted {
            // Pure filler comes back as nothing, which leaves nothing to type.
            Ok(Some(answer)) if answer.is_empty() => {
                text.text.clear();
                text.fired.clear();
                text.press_enter = false;
            }
            Ok(Some(answer)) => {
                // The model did the rewriting; the rule pass's count is the
                // best estimate of how much it fixed.
                let edits = Edits {
                    replacements: 0,
                    spellings: 0,
                    ..text.edits
                };
                let finished = format::finish(&answer, &context.options(), edits);
                text.fixes = finished.edits.total();
                text.edits = finished.edits;
                text.fired = finished.fired;
                text.text = finished.text;
                text.rewritten = true;
            }
            Ok(None) => {
                text.fallback = Some(
                    "The language model's answer did not look like a cleanup, so the built-in formatter was used"
                        .into(),
                )
            }
            Err(error) => text.fallback = Some(error),
        }
        Ok(text)
    }
}

pub struct Command<'a> {
    pub rewriter: Option<&'a dyn Rewriter>,
}

impl CleanupService for Command<'_> {
    fn name(&self) -> &str {
        "command"
    }

    fn clean(&self, mut text: Text, context: &Context) -> Result<Text> {
        let rewriter = self
            .rewriter
            .ok_or("Command Mode needs the language model. Turn it on in Settings.")?;
        let (system, user) = command_prompt(&context.selection, &text.heard, &context.vocabulary);
        let start = Instant::now();
        let answered = rewriter.rewrite_timed(&system, &user);
        let took = start.elapsed();
        text.asked = Some(Timed {
            stage: Stage::Model,
            start,
            took,
            detail: Detail {
                words: trace::words(&text.heard),
                model: answered.as_ref().ok().map(|(_, model)| *model),
                ..Detail::default()
            },
        });
        let (answer, _) = answered?;
        text.rewrite_ms = took.as_millis() as u32;
        text.text = vet_command(&answer).ok_or("The language model returned nothing for that command")?;
        text.rewritten = true;
        Ok(text)
    }
}
