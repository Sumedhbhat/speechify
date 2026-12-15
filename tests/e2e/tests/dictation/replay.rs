use serde::Deserialize;
use speechify_core::{Event, Platform, Recording, Result};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const CHUNK: usize = 1_600;

#[derive(Deserialize)]
pub struct Clip {
    pub audio: String,
    pub transcript: String,
}

impl Clip {
    pub fn all() -> Vec<Clip> {
        let list = std::fs::read_to_string(fixtures().join("clips.json")).unwrap();
        serde_json::from_str(&list).unwrap()
    }

    fn samples(&self) -> Vec<f32> {
        let mut reader = hound::WavReader::open(fixtures().join(&self.audio)).unwrap();
        reader
            .samples::<i16>()
            .map(|sample| sample.unwrap() as f32 / 32_768.0)
            .collect()
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub struct Replay {
    unheard: Rc<RefCell<Vec<f32>>>,
    pasted: Vec<String>,
}

impl Replay {
    pub fn holding_key_through(clip: &Clip) -> Replay {
        Replay {
            unheard: Rc::new(RefCell::new(clip.samples())),
            pasted: Vec::new(),
        }
    }

    pub fn pasted(&self) -> &[String] {
        &self.pasted
    }
}

impl Platform for Replay {
    type Recording = Playback;

    fn key_held(&self) -> bool {
        !self.unheard.borrow().is_empty()
    }

    fn record(&mut self) -> Result<Playback> {
        Ok(Playback(self.unheard.clone()))
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        self.pasted.push(text.to_string());
        Ok(())
    }

    fn report(&mut self, event: Event) {
        if let Event::Failed(error) = event {
            panic!("dictation failed: {error}");
        }
    }
}

pub struct Playback(Rc<RefCell<Vec<f32>>>);

impl Recording for Playback {
    fn take(&mut self) -> Vec<f32> {
        let mut unheard = self.0.borrow_mut();
        let end = unheard.len().min(CHUNK);
        unheard.drain(..end).collect()
    }

    fn stop(self) -> Vec<f32> {
        self.0.borrow_mut().drain(..).collect()
    }
}
