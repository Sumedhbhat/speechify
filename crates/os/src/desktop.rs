use crate::{Keys, Microphone, Paster};
use speechify_core::{Key, Platform, Result};

pub struct Desktop {
    keys: Keys,
    paster: Paster,
}

impl Desktop {
    pub fn new() -> Result<Desktop> {
        Ok(Desktop {
            keys: Keys::new()?,
            paster: Paster::new()?,
        })
    }
}

impl Platform for Desktop {
    type Recording = Microphone;

    fn key_held(&self, key: Key) -> bool {
        self.keys.held(key)
    }

    fn record(&mut self) -> Result<Microphone> {
        Microphone::open()
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        self.paster.paste(text)
    }
}
