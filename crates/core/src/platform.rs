use crate::{Event, Key, Result};

pub trait Platform {
    type Recording: Recording;

    fn key_held(&self, key: Key) -> bool;
    fn record(&mut self) -> Result<Self::Recording>;
    fn paste(&mut self, text: &str) -> Result<()>;

    fn running(&self) -> bool {
        true
    }
}

pub trait Recording {
    fn take(&mut self) -> Result<Vec<f32>>;
    fn stop(self) -> Result<Vec<f32>>;
}

pub trait Feedback {
    fn report(&mut self, event: Event);
}
