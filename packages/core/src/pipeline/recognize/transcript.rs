use crate::asr::Heard;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transcript {
    pub raw: String,
    pub speech_ms: u64,
    pub heard: Vec<Heard>,
    pub pieces: usize,
    pub parts: Vec<String>,
    pub revised: bool,
}
