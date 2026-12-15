mod rules;
mod terms;
mod tokens;
mod vocabulary;

pub use terms::{Term, resolve};
use tokens::Kept;
use vocabulary::Vocabulary;

pub trait TextStage: Send {
    fn apply(&self, text: &str) -> String;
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

    pub fn for_dictation(cleanup: bool, terms: &[Term]) -> TextPipeline {
        let mut stages: Vec<Box<dyn TextStage>> = Vec::new();
        if !terms.is_empty() {
            stages.push(Box::new(Vocabulary::new(terms)));
        }
        if cleanup {
            stages.extend(TextPipeline::rules_keeping(&terms::spellings(terms)).stages);
        }
        TextPipeline::new(stages)
    }

    pub fn apply(&self, text: &str) -> String {
        self.stages
            .iter()
            .fold(text.to_string(), |text, stage| stage.apply(&text))
    }
}
