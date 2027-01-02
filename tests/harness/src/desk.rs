use speechify_core::{Key, KeyEvent, Listener, Platform, Result};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, Instant};

const CHUNK: usize = 1_600;
const IN_FLIGHT: usize = 3_200;
const BETWEEN_CHUNKS: Duration = Duration::from_millis(10);
const LIVE_CHUNK: Duration = Duration::from_millis(100);
const FLOOD_CHUNK: usize = 160_000;
const PATIENCE: Duration = Duration::from_secs(60);
const OPENING: Duration = Duration::from_secs(5);

pub enum Step {
    Press,
    Release,
    Wait(u64),
    Unplug,
    Speak {
        recording: usize,
        audio: Vec<f32>,
    },
    SpeakAt {
        recording: usize,
        audio: Vec<f32>,
        pace: Pace,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Quick,
    Live,
    Flood,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    MicrophoneOpened,
    Pasted,
}

#[derive(Default)]
struct Stage {
    keys: Option<Sender<KeyEvent>>,
    listeners: Vec<Listener>,
    moments: Vec<Moment>,
    key_down: bool,
    opened_before_press: usize,
    in_flight: Option<(Listener, Vec<f32>)>,
    pasted: Vec<String>,
    pasted_with_key_down: bool,
    released_at: Option<Instant>,
    closed_with_key_down: usize,
}

#[derive(Clone, Default)]
pub struct Desk(Arc<(Mutex<Stage>, Condvar)>);

impl Desk {
    fn stage(&self) -> MutexGuard<'_, Stage> {
        self.0.0.lock().unwrap()
    }

    fn changed(&self) {
        self.0.1.notify_all();
    }

    fn wait_until(&self, ready: impl Fn(&Stage) -> bool) -> MutexGuard<'_, Stage> {
        self.wait_at_most(PATIENCE, ready)
    }

    fn wait_at_most(&self, patience: Duration, ready: impl Fn(&Stage) -> bool) -> MutexGuard<'_, Stage> {
        let (stage, changed) = &*self.0;
        let (stage, _) = changed
            .wait_timeout_while(stage.lock().unwrap(), patience, |stage| !ready(stage))
            .unwrap();
        stage
    }

    pub fn press(&self, key: Key) {
        self.send(key, true);
    }

    pub fn release(&self, key: Key) {
        self.send(key, false);
        sleep(BETWEEN_CHUNKS);
        if let Some((listener, last)) = self.stage().in_flight.take() {
            listener.hear(last, Instant::now());
        }
    }

    fn send(&self, key: Key, down: bool) {
        let mut stage = self.wait_until(|stage| stage.keys.is_some());
        stage.key_down = down;
        if down {
            stage.opened_before_press = stage.listeners.len();
        }
        let at = Instant::now();
        if !down {
            stage.released_at = Some(at);
        }
        if let Some(keys) = &stage.keys {
            let _ = keys.send(KeyEvent { key, down, at });
        }
    }

    pub fn speak(&self, recording: usize, audio: &[f32]) {
        self.speak_at(recording, audio, Pace::Quick);
    }

    pub fn speak_at(&self, recording: usize, audio: &[f32], pace: Pace) {
        let listener = self.wait_until(|stage| stage.listeners.len() >= recording).listeners[recording - 1].clone();
        let (now, last) = audio.split_at(audio.len().saturating_sub(IN_FLIGHT));
        let began = Instant::now();
        let size = if pace == Pace::Flood { FLOOD_CHUNK } else { CHUNK };
        for (index, chunk) in now.chunks(size).enumerate() {
            listener.hear(chunk.to_vec(), Instant::now());
            match pace {
                Pace::Quick => sleep(BETWEEN_CHUNKS),
                Pace::Live => {
                    let due = began + LIVE_CHUNK * (u32::try_from(index).unwrap_or(u32::MAX) + 1);
                    sleep(due.saturating_duration_since(Instant::now()));
                }
                Pace::Flood => {}
            }
        }
        self.stage().in_flight = Some((listener, last.to_vec()));
    }

    pub fn unplug_microphone(&self) {
        if let Some(listener) = self.stage().listeners.last() {
            listener.fail("the microphone was unplugged".to_string());
        }
    }

    pub fn speak_into_this_press(&self, audio: &[f32]) -> Result<()> {
        let opened = |stage: &Stage| stage.listeners.len() > stage.opened_before_press;
        let stage = self.wait_at_most(OPENING, opened);
        if !opened(&stage) {
            return Err("the last press opened no recording".into());
        }
        let recording = stage.listeners.len();
        drop(stage);
        self.speak(recording, audio);
        Ok(())
    }

    pub fn play(&self, key: Key, steps: Vec<Step>) -> JoinHandle<()> {
        let desk = self.clone();
        std::thread::spawn(move || {
            let _unplugged_at_the_end = Unplug(desk.clone());
            for step in steps {
                match step {
                    Step::Press => desk.press(key),
                    Step::Release => desk.release(key),
                    Step::Wait(millis) => sleep(Duration::from_millis(millis)),
                    Step::Unplug => desk.unplug_microphone(),
                    Step::Speak { recording, audio } => desk.speak(recording, &audio),
                    Step::SpeakAt { recording, audio, pace } => desk.speak_at(recording, &audio, pace),
                }
            }
        })
    }

    pub fn pasted(&self) -> Vec<String> {
        self.stage().pasted.clone()
    }

    pub fn pasted_with_key_down(&self) -> bool {
        self.stage().pasted_with_key_down
    }

    pub fn released_at(&self) -> Option<Instant> {
        self.stage().released_at
    }

    pub fn microphones_closed_with_key_down(&self) -> usize {
        self.stage().closed_with_key_down
    }

    pub fn moments(&self) -> Vec<Moment> {
        std::mem::take(&mut self.stage().moments)
    }
}

struct Unplug(Desk);

impl Drop for Unplug {
    fn drop(&mut self) {
        self.0.0.0.lock().unwrap_or_else(PoisonError::into_inner).keys = None;
    }
}

impl Platform for Desk {
    type Microphone = Microphone;

    fn keys(&mut self) -> Result<Receiver<KeyEvent>> {
        let (sender, keys) = channel();
        self.stage().keys = Some(sender);
        self.changed();
        Ok(keys)
    }

    fn microphone(&self) -> Microphone {
        Microphone(self.clone())
    }

    fn paste(&mut self, text: &str) -> Result<()> {
        let mut stage = self.stage();
        stage.moments.push(Moment::Pasted);
        stage.pasted_with_key_down |= stage.key_down;
        stage.pasted.push(text.to_string());
        Ok(())
    }
}

pub struct Microphone(Desk);

impl speechify_core::Microphone for Microphone {
    type Recording = Open;

    fn record(&self, listener: Listener) -> Result<Open> {
        let mut stage = self.0.stage();
        stage.listeners.push(listener);
        stage.moments.push(Moment::MicrophoneOpened);
        drop(stage);
        self.0.changed();
        Ok(Open(self.0.clone()))
    }
}

pub struct Open(Desk);

impl Drop for Open {
    fn drop(&mut self) {
        let mut stage = self.0.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        if stage.key_down {
            stage.closed_with_key_down += 1;
        }
    }
}
