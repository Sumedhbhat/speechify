use super::devices::prepare;
use super::status::explain;
use crate::Result;
use std::ops::Range;
use std::path::Path;
use transcribe_cpp::{Backend, Model, ModelOptions, Role, VadOptions, VadSession, VadSessionOptions};

pub const DETECTOR_FILE: &str = "silero-vad-v6.2-F32.gguf";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detection {
    pub threshold: f64,
    pub min_speech_ms: i32,
    pub min_silence_ms: i32,
}

pub struct Detector(VadSession);

impl Detector {
    pub fn open(path: &Path, device: &str) -> Result<Self> {
        prepare(device)?;
        let options = ModelOptions {
            backend: Backend::Cpu,
            ..Default::default()
        };
        let model = Model::load_with(path, &options).map_err(explain)?;
        if !model.roles().contains(Role::Vad) {
            return Err("That file is not a voice-detection model".into());
        }
        model
            .vad_session_with(&VadSessionOptions { n_threads: 1 })
            .map(Self)
            .map_err(explain)
    }

    pub fn speech(&mut self, audio: &[f32], how: &Detection) -> Result<Vec<Range<usize>>> {
        if audio.is_empty() {
            return Ok(Vec::new());
        }
        let options = VadOptions {
            threshold: how.threshold,
            min_speech_ms: how.min_speech_ms,
            min_silence_ms: how.min_silence_ms,
            ..Default::default()
        };
        let result = self.0.run(audio, &options).map_err(explain)?;
        Ok(result
            .segments
            .into_iter()
            .map(|s| s.start_sample as usize..(s.end_sample as usize).min(audio.len()))
            .collect())
    }
}
