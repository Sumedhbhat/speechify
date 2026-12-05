use crate::Result;
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Copy, Default)]
pub struct Hint<'a> {
    /// ISO code such as "en"; empty lets the model detect it.
    pub language: &'a str,
    pub vocabulary: &'a [String],
    /// What was said just before this audio, when a recording is recognised
    /// in pieces. Whisper continues the style and spelling of its prompt.
    pub previous: &'a str,
}

pub trait Recognizer {
    /// Transcribes 16 kHz mono audio.
    fn transcribe(&mut self, audio: &[f32], hint: &Hint) -> Result<String>;
    fn name(&self) -> &str;
    /// Where the speech is, as sample ranges, judged at `threshold` (a speech
    /// probability), if this recogniser has a voice detector. `None` means
    /// "no detector": the loudness trim is used.
    fn detect(&mut self, _audio: &[f32], _threshold: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
        None
    }
    fn heard(&self) -> Vec<Heard> {
        Vec::new()
    }
    fn transcribe_until(&mut self, audio: &[f32], hint: &Hint, _stop: &AtomicBool) -> Result<String> {
        self.transcribe(audio, hint)
    }
    /// Another handle on this recogniser, for a thread of its own, if it
    /// can be used from one. `None` means it works only where it is.
    fn share(&mut self) -> Option<Box<dyn Recognizer + Send>> {
        None
    }
    fn busy(&self) -> bool {
        false
    }
    fn streams(&self) -> bool {
        false
    }
    /// Starts a stream, abandoning whatever one came before, unless `stop`
    /// is already set: a cancelled start must not reset a newer stream.
    fn stream_start(&mut self, _hint: &Hint, _stop: &AtomicBool) -> Result<()> {
        Err(NOT_STREAMING.into())
    }
    fn stream_feed(&mut self, _audio: &[f32], _stop: &AtomicBool) -> Result<Streamed> {
        Err(NOT_STREAMING.into())
    }
    fn stream_end(&mut self, _stop: &AtomicBool) -> Result<Streamed> {
        Err(NOT_STREAMING.into())
    }
}

pub const NOT_STREAMING: &str = "This speech model cannot recognise speech as it comes";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Streamed {
    pub settled: String,
    pub full: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Heard {
    pub word: String,
    pub p: f32,
}
