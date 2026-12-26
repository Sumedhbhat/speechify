use serde::Deserialize;
use speechify_core::{Event, Feedback, Key, KeyEvent, Listener, Platform, Result};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

const CHUNK: usize = 1_600;
const IN_FLIGHT: usize = 3_200;
const BETWEEN_CHUNKS: Duration = Duration::from_millis(10);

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

    pub fn spoken_into(&self, recording: usize) -> Step {
        let audio = self.samples();
        Step::Speak { recording, audio }
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub enum Step {
    Press,
    Release,
    Wait(u64),
    Speak { recording: usize, audio: Vec<f32> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Moment {
    MicrophoneOpened,
    Pasted,
}

#[derive(Default)]
struct Stage {
    listeners: Vec<Listener>,
    moments: Vec<Moment>,
    key_down: bool,
    in_flight: Option<(Listener, Vec<f32>)>,
}

#[derive(Clone, Default)]
struct Shared(Arc<(Mutex<Stage>, Condvar)>);

impl Shared {
    fn stage(&self) -> MutexGuard<'_, Stage> {
        self.0.0.lock().unwrap()
    }

    fn listener(&self, recording: usize) -> Listener {
        let (stage, opened) = &*self.0;
        let waiting = |stage: &mut Stage| stage.listeners.len() < recording;
        let (stage, _) = opened
            .wait_timeout_while(stage.lock().unwrap(), Duration::from_secs(60), waiting)
            .unwrap();
        stage.listeners[recording - 1].clone()
    }
}

pub struct Replay {
    key: Key,
    steps: Vec<Step>,
    shared: Shared,
    pub pasted: Vec<String>,
    pub pasted_with_key_down: bool,
}

impl Replay {
    pub fn new(key: Key, steps: Vec<Step>) -> Replay {
        Replay {
            key,
            steps,
            shared: Shared::default(),
            pasted: Vec::new(),
            pasted_with_key_down: false,
        }
    }

    pub fn holding_key_through(clip: &Clip) -> Replay {
        Replay::new(Key::RightShift, vec![Step::Press, clip.spoken_into(1), Step::Release])
    }

    pub fn moments(&self) -> Vec<Moment> {
        std::mem::take(&mut self.shared.stage().moments)
    }
}

impl Platform for Replay {
    type Microphone = Microphone;

    fn keys(&mut self) -> Result<Receiver<KeyEvent>> {
        let (sender, keys) = channel();
        let (key, shared) = (self.key, self.shared.clone());
        let steps = std::mem::take(&mut self.steps);
        std::thread::spawn(move || {
            for step in steps {
                play(step, key, &shared, &sender);
            }
        });
        Ok(keys)
    }

    fn microphone(&self) -> Microphone {
        Microphone(self.shared.clone())
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        let mut stage = self.shared.stage();
        stage.moments.push(Moment::Pasted);
        self.pasted_with_key_down |= stage.key_down;
        self.pasted.push(text.to_string());
        Ok(())
    }
}

fn play(step: Step, key: Key, shared: &Shared, keys: &Sender<KeyEvent>) {
    let press = |down| {
        shared.stage().key_down = down;
        let at = Instant::now();
        keys.send(KeyEvent { key, down, at }).unwrap();
    };
    match step {
        Step::Press => press(true),
        Step::Release => {
            press(false);
            sleep(BETWEEN_CHUNKS);
            if let Some((listener, last)) = shared.stage().in_flight.take() {
                listener.hear(last, Instant::now());
            }
        }
        Step::Wait(millis) => sleep(Duration::from_millis(millis)),
        Step::Speak { recording, audio } => {
            let listener = shared.listener(recording);
            let (now, last) = audio.split_at(audio.len() - IN_FLIGHT);
            for chunk in now.chunks(CHUNK) {
                listener.hear(chunk.to_vec(), Instant::now());
                sleep(BETWEEN_CHUNKS);
            }
            shared.stage().in_flight = Some((listener, last.to_vec()));
        }
    }
}

pub struct Microphone(Shared);

impl speechify_core::Microphone for Microphone {
    type Recording = ();

    fn record(&self, listener: Listener) -> Result<()> {
        let mut stage = self.0.stage();
        stage.listeners.push(listener);
        stage.moments.push(Moment::MicrophoneOpened);
        self.0.0.1.notify_all();
        Ok(())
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
