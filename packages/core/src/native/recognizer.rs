use super::engine::Engine;
use super::status::explain;
use super::words::group;
use crate::asr::{Hint, Recognizer, Streamed, NOT_STREAMING};
use crate::Result;
use std::ops::Range;
use transcribe_cpp::CancelToken;

impl Recognizer for Engine {
    fn transcribe(&mut self, audio: &[f32], hint: &Hint) -> Result<String> {
        self.transcribe_until(audio, hint, &CancelToken::new())
    }

    fn transcribe_until(&mut self, audio: &[f32], hint: &Hint, stop: &CancelToken) -> Result<String> {
        let run = self.offline_options(hint)?;
        let limit = self.capabilities.max_audio_ms;
        let max_samples = if limit > 0 { limit as usize * 16 } else { 600_000 * 16 };
        self.idle().set_cancel_token(stop);
        self.heard.clear();
        let mut pieces = Vec::new();
        for chunk in audio.chunks(max_samples.max(16_000)) {
            let result = self.idle().run(chunk, &run).map_err(explain)?;
            pieces.push(result.text.trim().to_string());
            self.heard
                .extend(group(result.tokens.into_iter().map(|t| (t.text, t.p))));
        }
        Ok(pieces.join(" ").trim().to_string())
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn heard(&self) -> Vec<crate::asr::Heard> {
        self.heard.clone()
    }

    fn streams(&self) -> bool {
        self.capabilities.supports_streaming
    }

    fn stream_start(&mut self, hint: &Hint, stop: &CancelToken) -> Result<()> {
        if !self.streams() {
            return Err(NOT_STREAMING.into());
        }
        self.begin(&self.options(hint)?, stop)
    }

    fn stream_feed(&mut self, audio: &[f32], stop: &CancelToken) -> Result<Streamed> {
        self.step(Some(audio), stop)
    }

    fn stream_end(&mut self, stop: &CancelToken) -> Result<Streamed> {
        self.step(None, stop)
    }

    fn detect(&mut self, audio: &[f32], threshold: f64) -> Option<Result<Vec<Range<usize>>>> {
        let detector = self.detector.as_mut()?;
        Some(detector.speech(
            audio,
            &crate::native::Detection {
                threshold,
                ..crate::audio::DETECTION
            },
        ))
    }
}
