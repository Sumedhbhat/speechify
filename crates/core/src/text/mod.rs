mod model;
mod rules;
mod terms;
mod tokens;
mod vocabulary;

use crate::Result;
pub use model::Chat;
use model::Polish;
pub use terms::{Term, resolve};
use tokens::Kept;
use vocabulary::Vocabulary;

pub trait TextStage: Send {
    fn apply(&self, text: &str) -> Result<String>;
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    pub problems: Vec<String>,
}

pub struct TextPipeline {
    stages: Vec<Box<dyn TextStage>>,
}

impl TextPipeline {
    pub fn new(stages: Vec<Box<dyn TextStage>>) -> TextPipeline {
        TextPipeline { stages }
    }

    pub fn rules() -> TextPipeline {
        TextPipeline::rules_keeping(&Kept::new())
    }

    fn rules_keeping(kept: &Kept) -> TextPipeline {
        TextPipeline::new(vec![
            Box::new(rules::Fillers { kept: kept.clone() }),
            Box::new(rules::Repeats { kept: kept.clone() }),
            Box::new(rules::Tidy { kept: kept.clone() }),
        ])
    }

    pub fn for_dictation(cleanup: bool, terms: &[Term], polish: Option<Chat>) -> TextPipeline {
        let mut stages: Vec<Box<dyn TextStage>> = Vec::new();
        if !terms.is_empty() {
            stages.push(Box::new(Vocabulary::new(terms)));
        }
        if cleanup {
            stages.extend(TextPipeline::rules_keeping(&terms::spellings(terms)).stages);
        }
        if let Some(chat) = polish {
            stages.push(Box::new(Polish::new(chat, terms)));
        }
        TextPipeline::new(stages)
    }

    pub fn apply(&self, text: &str) -> Cleaned {
        let mut cleaned = Cleaned {
            text: text.to_string(),
            problems: Vec::new(),
        };
        for stage in &self.stages {
            match stage.apply(&cleaned.text) {
                Ok(text) => cleaned.text = text,
                Err(problem) => cleaned.problems.push(problem.to_string()),
            }
        }
        cleaned
    }
}
