use crate::asr::Heard;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transcript {
    pub raw: String,
    pub speech_ms: u64,
    pub heard: Vec<Heard>,
    pub pieces: usize,
    pub parts: Vec<String>,
    /// The pieces handed out while recording are not the start of `raw`:
    /// a streaming model changed its mind about them, or failed and the
    /// whole recording was recognised again.
    pub revised: bool,
}
