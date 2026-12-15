use serde::Deserialize;
use speechify_core::{Event, Feedback, Key, Platform, Recording, Result};
use std::cell::RefCell;
use std::collections::VecDeque;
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

    pub fn samples(&self) -> Vec<f32> {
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

#[derive(Clone, Copy)]
pub enum Step {
    For { held: bool, polls: u32 },
    WhileSpeaking { held: bool },
}

struct Script {
    steps: VecDeque<Step>,
    unheard: Vec<f32>,
}

impl Script {
    fn key_held(&mut self) -> Option<bool> {
        loop {
            match self.steps.front_mut()? {
                Step::For { polls: 0, .. } => {
                    self.steps.pop_front();
                }
                Step::For { held, polls } => {
                    *polls -= 1;
                    return Some(*held);
                }
                Step::WhileSpeaking { held } if !self.unheard.is_empty() => return Some(*held),
                Step::WhileSpeaking { .. } => {
                    self.steps.pop_front();
                }
            }
        }
    }

    fn speaking(&self) -> bool {
        matches!(self.steps.front(), Some(Step::WhileSpeaking { .. }))
    }
}

pub struct Replay {
    key: Key,
    script: Rc<RefCell<Script>>,
    pub pasted: Vec<String>,
}

impl Replay {
    pub fn new(key: Key, audio: Vec<f32>, steps: impl IntoIterator<Item = Step>) -> Replay {
        let script = Script {
            steps: steps.into_iter().collect(),
            unheard: audio,
        };
        Replay {
            key,
            script: Rc::new(RefCell::new(script)),
            pasted: Vec::new(),
        }
    }

    pub fn holding_key_through(clip: &Clip) -> Replay {
        Replay::new(Key::RightShift, clip.samples(), [Step::WhileSpeaking { held: true }])
    }

    pub fn tapping_key() -> Replay {
        Replay::new(Key::RightShift, Vec::new(), [Step::For { held: true, polls: 1 }])
    }
}

impl Platform for Replay {
    type Recording = Playback;

    fn key_held(&self, key: Key) -> bool {
        key == self.key && self.script.borrow_mut().key_held().unwrap_or(false)
    }

    fn record(&mut self) -> Result<Playback> {
        Ok(Playback(self.script.clone()))
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        self.pasted.push(text.to_string());
        Ok(())
    }

    fn running(&self) -> bool {
        !self.script.borrow().steps.is_empty()
    }
}

pub struct Playback(Rc<RefCell<Script>>);

impl Recording for Playback {
    fn take(&mut self) -> Result<Vec<f32>> {
        let mut script = self.0.borrow_mut();
        if !script.speaking() {
            return Ok(Vec::new());
        }
        let end = script.unheard.len().min(CHUNK);
        Ok(script.unheard.drain(..end).collect())
    }

    fn stop(self) -> Result<Vec<f32>> {
        let mut script = self.0.borrow_mut();
        Ok(if script.speaking() { std::mem::take(&mut script.unheard) } else { Vec::new() })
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
