use crate::{Result, Transcript};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

pub enum Event {
    Ready,
    Heard(Transcript),
    Finished(String),
    Cancelled,
    Failed(String),
}

#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    pub down: bool,
    pub at: Instant,
}

pub trait Platform {
    type Microphone: Microphone;

    fn keys(&mut self) -> Result<Receiver<KeyEvent>>;
    fn microphone(&self) -> Self::Microphone;
    fn paste(&mut self, text: &str) -> Result<()>;
}

pub trait Microphone: Send {
    type Recording: Send + 'static;

    fn record(&self, listener: Listener) -> Result<Self::Recording>;
}

pub trait Feedback {
    fn report(&mut self, event: Event);
}

pub(crate) enum Sound {
    Heard(Vec<f32>),
    Lost(String),
    Released(Released),
}

pub(crate) enum Released {
    TooSoon,
    Spoken,
}

pub(crate) struct Tail {
    pub key_up: Instant,
    pub heard: Sender<()>,
}

#[derive(Clone)]
pub struct Listener {
    pub(crate) sound: Sender<Sound>,
    pub(crate) tail: Arc<OnceLock<Tail>>,
}

impl Listener {
    pub fn hear(&self, samples: Vec<f32>, captured_until: Instant) {
        let _ = self.sound.send(Sound::Heard(samples));
        if let Some(tail) = self.tail.get()
            && captured_until >= tail.key_up
        {
            let _ = tail.heard.send(());
        }
    }

    pub fn fail(&self, reason: String) {
        let _ = self.sound.send(Sound::Lost(reason));
    }
}
