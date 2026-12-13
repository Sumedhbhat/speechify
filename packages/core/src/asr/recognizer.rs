use crate::Result;
use transcribe_cpp::CancelToken;

#[derive(Debug, Clone, Copy, Default)]
pub struct Hint<'a> {
    pub language: &'a str,
    pub vocabulary: &'a [String],
    pub previous: &'a str,
}

pub trait Recognizer {
    fn transcribe(&mut self, audio: &[f32], hint: &Hint) -> Result<String>;
    fn name(&self) -> &str;
    fn detect(&mut self, _audio: &[f32], _threshold: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
        None
    }
    fn heard(&self) -> Vec<Heard> {
        Vec::new()
    }
    fn transcribe_until(&mut self, audio: &[f32], hint: &Hint, _stop: &CancelToken) -> Result<String> {
        self.transcribe(audio, hint)
    }
    fn share(&mut self) -> Option<Box<dyn Recognizer + Send>> {
        None
    }
    fn busy(&self) -> bool {
        false
    }
    fn streams(&self) -> bool {
        false
    }
    fn stream_start(&mut self, _hint: &Hint, _stop: &CancelToken) -> Result<()> {
        Err(NOT_STREAMING.into())
    }
    fn stream_feed(&mut self, _audio: &[f32], _stop: &CancelToken) -> Result<Streamed> {
        Err(NOT_STREAMING.into())
    }
    fn stream_end(&mut self, _stop: &CancelToken) -> Result<Streamed> {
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
