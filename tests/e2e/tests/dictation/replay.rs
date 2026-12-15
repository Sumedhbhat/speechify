use serde::Deserialize;
use speechify_core::{Event, Feedback, Key, Platform, Recording, Result};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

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
    For { held: bool, millis: u64 },
    WhileSpeaking { held: bool },
}

struct Script {
    steps: VecDeque<Step>,
    unheard: Vec<f32>,
    step_started: Option<Instant>,
}

impl Script {
    fn key_held(&mut self) -> Option<bool> {
        loop {
            let started = *self.step_started.get_or_insert_with(Instant::now);
            match *self.steps.front()? {
                Step::For { held, millis } if started.elapsed() < Duration::from_millis(millis) => return Some(held),
                Step::WhileSpeaking { held } if !self.unheard.is_empty() => return Some(held),
                _ => {
                    self.steps.pop_front();
                    self.step_started = None;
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
    pub pasted_with_key_down: bool,
}

impl Replay {
    pub fn new(key: Key, audio: Vec<f32>, steps: impl IntoIterator<Item = Step>) -> Replay {
        let script = Script {
            steps: steps.into_iter().collect(),
            unheard: audio,
            step_started: None,
        };
        Replay {
            key,
            script: Rc::new(RefCell::new(script)),
            pasted: Vec::new(),
            pasted_with_key_down: false,
        }
    }

    pub fn holding_key_through(clip: &Clip) -> Replay {
        Replay::new(Key::RightShift, clip.samples(), [Step::WhileSpeaking { held: true }])
    }

    pub fn tapping_key() -> Replay {
        Replay::new(Key::RightShift, Vec::new(), [Step::For { held: true, millis: 20 }])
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
        self.pasted_with_key_down |= self.script.borrow_mut().key_held().unwrap_or(false);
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
