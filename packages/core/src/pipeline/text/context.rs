use crate::context::{Category, Target};
use crate::format::Edits;
use crate::trace::Timed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Dictation,
    Block { said: usize, last: bool },
}

#[derive(Debug, Clone)]
pub struct TextContext {
    pub part: Part,
    pub before: String,
    pub target: Target,
    pub category: Category,
    pub spoken: String,
    pub words: usize,
    pub edits: Edits,
    pub fired: Vec<usize>,
    pub press_enter: bool,
    pub rewritten: bool,
    pub rewrite_ms: u32,
    pub fallback: Option<String>,
    pub discarded: bool,
    pub asked: Option<Timed>,
    pub answered: Option<bool>,
}

impl TextContext {
    pub fn new(part: Part, before: &str, target: &Target, category: Category) -> TextContext {
        TextContext {
            part,
            before: before.to_string(),
            target: target.clone(),
            category,
            spoken: String::new(),
            words: 0,
            edits: Edits::default(),
            fired: vec![],
            press_enter: false,
            rewritten: false,
            rewrite_ms: 0,
            fallback: None,
            discarded: false,
            asked: None,
            answered: None,
        }
    }

    pub fn hear(&mut self, text: &str) {
        self.spoken = text.to_string();
        self.words = text.split_whitespace().count();
    }

    pub fn correct(&mut self, text: &str) {
        self.spoken = text.to_string();
    }

    pub fn dictation(&self) -> bool {
        self.part == Part::Dictation
    }

    pub fn last(&self) -> bool {
        match self.part {
            Part::Dictation => true,
            Part::Block { last, .. } => last,
        }
    }

    pub fn said(&self) -> usize {
        match self.part {
            Part::Dictation => 0,
            Part::Block { said, .. } => said,
        }
    }

    pub fn literal(&self) -> bool {
        self.category.literal()
    }
}
