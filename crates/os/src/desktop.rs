use crate::{Microphone, Paster, keys};
use speechify_core::{KeyEvent, Platform, Result};
use std::sync::mpsc::Receiver;

pub struct Desktop {
    keys: Option<Receiver<KeyEvent>>,
    paster: Paster,
}

impl Desktop {
    pub fn new() -> Result<Desktop> {
        Ok(Desktop {
            keys: Some(keys::listen()?),
            paster: Paster::new()?,
        })
    }
}

impl Platform for Desktop {
    type Microphone = Microphone;

    fn keys(&mut self) -> Result<Receiver<KeyEvent>> {
        let keys = self.keys.take().ok_or("the keyboard is already being listened to")?;
        while keys.try_recv().is_ok() {}
        Ok(keys)
    }

    fn microphone(&self) -> Microphone {
        Microphone
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        self.paster.paste(text)
    }
}
