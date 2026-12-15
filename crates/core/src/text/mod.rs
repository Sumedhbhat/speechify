mod polish;
mod rules;
mod terms;
mod tokens;
mod vocabulary;

use crate::Result;
use polish::Polish;
pub use polish::{POLISH, Rewriter};
pub use terms::{Term, resolve};
use tokens::Kept;
use vocabulary::Vocabulary;

pub trait TextStage: Send {
    fn name(&self) -> &'static str;
    fn apply(&self, text: &str) -> Result<String>;
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    pub problems: Vec<String>,
}

pub struct TextPipeline {
    stages: Vec<Box<dyn TextStage>>,
    polishes: bool,
}

impl TextPipeline {
    pub fn new(stages: Vec<Box<dyn TextStage>>) -> TextPipeline {
        TextPipeline {
            stages,
            polishes: false,
        }
    }

    pub fn polishes(&self) -> bool {
        self.polishes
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

    pub fn for_dictation(cleanup: bool, terms: &[Term], polish: Option<Box<dyn Rewriter>>) -> TextPipeline {
        let mut stages: Vec<Box<dyn TextStage>> = Vec::new();
        if !terms.is_empty() {
            stages.push(Box::new(Vocabulary::new(terms)));
        }
        if cleanup {
            stages.extend(TextPipeline::rules_keeping(&terms::spellings(terms)).stages);
        }
        let polishes = polish.is_some();
        if let Some(rewriter) = polish {
            stages.push(Box::new(Polish::new(rewriter, terms)));
        }
        TextPipeline { stages, polishes }
    }

    pub fn apply(&self, text: &str) -> Cleaned {
        let mut cleaned = Cleaned {
            text: text.to_string(),
            problems: Vec::new(),
        };
        for stage in &self.stages {
            let _timed = crate::insight::stage_span(stage.name()).entered();
            match stage.apply(&cleaned.text) {
                Ok(text) => cleaned.text = text,
                Err(problem) => cleaned.problems.push(problem.to_string()),
            }
        }
        cleaned
    }
}
