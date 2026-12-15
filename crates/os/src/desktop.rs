use crate::{Keys, Microphone, Paster};
use speechify_core::{Platform, Result};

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

    fn key_held(&self) -> bool {
        self.keys.held()
    }

    fn record(&mut self) -> Result<Microphone> {
        Microphone::open()
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        self.paster.paste(text)
    }
}
