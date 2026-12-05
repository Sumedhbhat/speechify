use crate::asr::{isolate, Recognizer};
use crate::audio::Trimmed;
use crate::pipeline::audio::{AudioStep, AudioStepFactory, DictationAudioStep};
use crate::Result;

pub const NAME: &str = "speech";
pub const PRIORITY: u16 = 10;

pub struct Speech;

impl AudioStep for Speech {
    fn apply(&self, audio: &[f32], detector: &mut dyn Recognizer) -> Result<Trimmed> {
        isolate(detector, audio)
    }
}

pub fn build() -> Box<dyn AudioStep> {
    Box::new(Speech)
}

inventory::submit! {
    DictationAudioStep(AudioStepFactory { name: NAME, priority: PRIORITY, build })
}
