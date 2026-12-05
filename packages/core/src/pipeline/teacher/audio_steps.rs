use super::TeacherAudioStep;
use crate::pipeline::audio::steps::speech;
use crate::pipeline::audio::AudioStepFactory;

inventory::submit! {
    TeacherAudioStep(AudioStepFactory {
        name: speech::NAME,
        priority: speech::PRIORITY,
        build: speech::build,
    })
}
