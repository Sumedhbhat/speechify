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

    pub fn joined_to(seconds: f32) -> Speech {
        let gap = vec![0.0; (GAP_SECONDS * RATE) as usize];
        let mut speech = Speech::default();
        for clip in Clip::all().iter().cycle() {
            if speech.samples.len() as f32 >= seconds * RATE {
                return speech;
            }
            speech.samples.extend(clip.samples());
            speech.samples.extend(&gap);
            speech.transcript.push_str(&clip.transcript);
            speech.transcript.push(' ');
        }
        speech
    }

    pub fn spoken_into(&self, recording: usize) -> Step {
        let audio = self.samples();
        Step::Speak { recording, audio }
    }
}

#[derive(Clone, Default)]
pub struct Speech {
    pub samples: Vec<f32>,
    pub transcript: String,
}

const RATE: f32 = 16_000.0;
const GAP_SECONDS: f32 = 0.3;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures")
}
