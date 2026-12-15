use crate::{terminal, Keys, Microphone, Paster};
use speechify_core::{Event, Platform, Result};

pub struct Desktop {
    keys: Keys,
    paster: Paster,
}

impl Desktop {
    pub fn new() -> Result<Desktop> {
        Ok(Desktop {
            keys: Keys::default(),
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

    fn report(&mut self, event: Event) {
        terminal::show(event);
    }
}
