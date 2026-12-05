use crate::asr::Recognizer;
use crate::audio::Trimmed;
use crate::Result;
use std::sync::OnceLock;

pub trait AudioStep {
    fn apply(&self, audio: &[f32], detector: &mut dyn Recognizer) -> Result<Trimmed>;
}

pub struct AudioStepFactory {
    pub name: &'static str,
    pub priority: u16,
    pub build: fn() -> Box<dyn AudioStep>,
}

pub struct DictationAudioStep(pub AudioStepFactory);

inventory::collect!(DictationAudioStep);

pub fn dictation_audio_steps() -> &'static [&'static AudioStepFactory] {
    static STEPS: OnceLock<Vec<&'static AudioStepFactory>> = OnceLock::new();
    STEPS.get_or_init(|| sorted(inventory::iter::<DictationAudioStep>.into_iter().map(|step| &step.0)))
}

pub fn sorted(factories: impl Iterator<Item = &'static AudioStepFactory>) -> Vec<&'static AudioStepFactory> {
    let mut factories: Vec<_> = factories.collect();
    factories.sort_by_key(|factory| (factory.priority, factory.name));
    factories
}
