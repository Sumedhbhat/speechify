use crate::{Result, Transcript};

pub enum Event {
    Ready,
    Heard(Transcript),
    Finished(String),
    Cancelled,
    Failed(String),
}

pub trait Platform {
    type Recording: Recording;

    fn key_held(&self) -> bool;
    fn record(&mut self) -> Result<Self::Recording>;
    fn paste(&mut self, text: &str) -> Result<()>;
}

pub trait Recording {
    fn take(&mut self) -> Result<Vec<f32>>;
    fn stop(self) -> Result<Vec<f32>>;
}

pub trait Feedback {
    fn report(&mut self, event: Event);
}
