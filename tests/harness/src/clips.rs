use crate::Step;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone, Deserialize)]
pub struct Clip {
    pub audio: String,
    pub transcript: String,
}

impl Clip {
    pub fn all() -> Vec<Clip> {
        let list = std::fs::read_to_string(fixtures().join("clips.json")).unwrap();
        serde_json::from_str(&list).unwrap()
    }

    pub fn named(audio: &str) -> Option<Clip> {
        Clip::all().into_iter().find(|clip| clip.audio.ends_with(audio))
    }

    pub fn samples(&self) -> Vec<f32> {
        let mut reader = hound::WavReader::open(fixtures().join(&self.audio)).unwrap();
        reader
            .samples::<i16>()
            .map(|sample| f32::from(sample.unwrap()) / 32_768.0)
            .collect()
    }

    pub fn spoken_into(&self, recording: usize) -> Step {
        let audio = self.samples();
        Step::Speak { recording, audio }
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures")
}
