use serde::Deserialize;
use speechify_core::{Event, Feedback, Platform, Recording, Result};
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
            .map(|sample| f32::from(sample.unwrap()) / 32_768.0)
            .collect()
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub struct Replay {
    unheard: Rc<RefCell<Vec<f32>>>,
    pub pasted: Vec<String>,
}

impl Replay {
    pub fn holding_key_through(clip: &Clip) -> Replay {
        Replay::playing(clip.samples())
    }

    pub fn tapping_key() -> Replay {
        Replay::playing(Vec::new())
    }

    fn playing(audio: Vec<f32>) -> Replay {
        Replay {
            unheard: Rc::new(RefCell::new(audio)),
            pasted: Vec::new(),
        }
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
}

pub struct Playback(Rc<RefCell<Vec<f32>>>);

impl Recording for Playback {
    fn take(&mut self) -> Result<Vec<f32>> {
        let mut unheard = self.0.borrow_mut();
        let end = unheard.len().min(CHUNK);
        Ok(unheard.drain(..end).collect())
    }

    fn stop(self) -> Result<Vec<f32>> {
        Ok(self.0.borrow_mut().drain(..).collect())
    }
}

#[derive(Default)]
pub struct Events {
    pub heard_before_finish: usize,
    pub finished: Vec<String>,
    pub cancelled: usize,
}

impl Feedback for Events {
    fn report(&mut self, event: Event) {
        match event {
            Event::Heard(_) if self.finished.is_empty() => self.heard_before_finish += 1,
            Event::Finished(text) => self.finished.push(text),
            Event::Cancelled => self.cancelled += 1,
            Event::Failed(error) => panic!("dictation failed: {error}"),
            _ => {}
        }
    }
}
