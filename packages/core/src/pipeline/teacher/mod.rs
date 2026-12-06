mod audio_steps;
mod text_steps;

use super::audio::{self, AudioStepFactory};
use super::compose::{compose_part, Destination};
use super::text::{sorted, Composed, Part, TextStepFactory};
use crate::asr::Recognizer;
use crate::audio::Trimmed;
use crate::context::{Category, Target};
use crate::llm::Rewriter;
use crate::services::RewriteCircuit;
use crate::settings::Settings;
use crate::store::Store;
use crate::Result;
use std::sync::OnceLock;

pub struct TeacherStep(pub TextStepFactory);

pub struct TeacherAudioStep(pub AudioStepFactory);

inventory::collect!(TeacherAudioStep);

pub fn teacher_audio_steps() -> &'static [&'static AudioStepFactory] {
    static STEPS: OnceLock<Vec<&'static AudioStepFactory>> = OnceLock::new();
    STEPS.get_or_init(|| audio::sorted(inventory::iter::<TeacherAudioStep>.into_iter().map(|step| &step.0)))
}

pub fn isolate_speech(detector: &mut dyn Recognizer, samples: &[f32]) -> Result<Trimmed> {
    audio::run_audio(teacher_audio_steps(), samples, detector, None)
}

inventory::collect!(TeacherStep);

pub fn teacher_steps() -> &'static [&'static TextStepFactory] {
    static STEPS: OnceLock<Vec<&'static TextStepFactory>> = OnceLock::new();
    STEPS.get_or_init(|| sorted(inventory::iter::<TeacherStep>.into_iter().map(|step| &step.0)))
}

pub fn compose(
    raw: &str,
    target: &Target,
    category: Category,
    settings: &Settings,
    store: &Store,
    rewriter: Option<&dyn Rewriter>,
) -> Option<Composed> {
    let to = Destination {
        target,
        category,
        settings,
        store,
        rewriter,
    };
    let circuit = (&mut RewriteCircuit::default(), 0);
    compose_part(raw, &to, circuit, Part::Dictation, "", teacher_steps(), false).composed
}
