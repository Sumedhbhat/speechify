use super::TeacherAudioStep;
use crate::pipeline::audio::steps::speech;

inventory::submit! {
    TeacherAudioStep(speech::STEP)
}
