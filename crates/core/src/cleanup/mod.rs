mod fillers;
mod repeats;
mod tidy;
mod words;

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
            Box::new(fillers::Fillers),
            Box::new(repeats::Repeats),
            Box::new(tidy::Tidy),
        ])
    }

    pub fn for_settings(settings: &crate::Settings) -> TextPipeline {
        if settings.cleanup { TextPipeline::rules() } else { TextPipeline::none() }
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
