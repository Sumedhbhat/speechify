use speechify_core::Result;

pub trait Microphone {
    fn start_capture(&mut self, microphone: &str) -> Result<()>;
    fn stop_capture(&mut self) -> Vec<f32>;
    fn recorded(&mut self, from: usize) -> Vec<f32>;
}
