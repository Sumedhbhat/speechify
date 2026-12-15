use crate::{Result, StreamText};

pub enum Event {
    Ready,
    Heard(StreamText),
    Finished(String),
    Failed(String),
}

pub trait Platform {
    type Recording: Recording;

    fn key_held(&self) -> bool;
    fn record(&mut self) -> Result<Self::Recording>;
    fn paste(&mut self, text: &str) -> Result<()>;
    fn report(&mut self, event: Event);
}

pub trait Recording {
    fn take(&mut self) -> Vec<f32>;
    fn stop(self) -> Vec<f32>;
}
