use speechify_core::Result;

pub trait Microphone {
    fn start_capture(&mut self, microphone: &str) -> Result<()>;
    /// Stops recording and returns 16 kHz mono samples.
    fn stop_capture(&mut self) -> Vec<f32>;
    /// The 16 kHz mono samples recorded so far, from sample `from` on,
    /// without stopping. The samples are those `stop_capture` will return.
    fn recorded(&mut self, from: usize) -> Vec<f32>;
}
