mod rules;
mod vocabulary;

pub use vocabulary::{Vocabulary, Word};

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
        TextPipeline::new(vec![
            Box::new(rules::Fillers),
            Box::new(rules::Repeats),
            Box::new(rules::Tidy),
        ])
    }

    pub fn for_settings(settings: &crate::Settings, vocabulary: &[Word]) -> TextPipeline {
        let mut stages: Vec<Box<dyn TextStage>> = Vec::new();
        if settings.cleanup {
            stages.extend(TextPipeline::rules().stages);
        }
        if !vocabulary.is_empty() {
            stages.push(Box::new(Vocabulary::new(vocabulary)));
        }
        TextPipeline::new(stages)
    }

    pub fn none() -> TextPipeline {
        TextPipeline::new(Vec::new())
    }

    pub fn apply(&self, text: &str) -> String {
        self.stages
            .iter()
            .fold(text.to_string(), |text, stage| stage.apply(&text))
    }
}
