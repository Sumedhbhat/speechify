use crate::platform::{Released, Sound, Tail};
use crate::{KeyEvent, Library, Listener, Microphone, Result, Settings};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

const SHORTEST_PRESS: Duration = Duration::from_millis(300);
const LONGEST_TAIL: Duration = Duration::from_millis(300);

pub enum Job<R> {
    Dictate(Press<R>),
    KeyUp,
}

pub struct Press<R> {
    pub settings: Settings,
    sounds: Receiver<Sound>,
    recording: OpenMicrophone<R>,
}

impl<R> Press<R> {
    pub fn hear(&self) -> Result<(Vec<f32>, Option<Released>)> {
        let mut samples = Vec::new();
        let first = self.sounds.recv()?;
        for sound in std::iter::once(first).chain(self.sounds.try_iter()) {
            match sound {
                Sound::Heard(more) => samples.extend(more),
                Sound::Lost(reason) => return Err(reason.into()),
                Sound::Released(released) => return Ok((samples, Some(released))),
            }
        }
        Ok((samples, None))
    }

    pub fn close_microphone(&self) {
        self.recording.close();
    }
}

struct OpenMicrophone<R>(Arc<Mutex<Option<R>>>);

impl<R> OpenMicrophone<R> {
    fn close(&self) {
        let recording = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(recording);
    }
}

struct Listening<R> {
    since: Instant,
    listener: Listener,
    recording: OpenMicrophone<R>,
}

impl<R: Send + 'static> Listening<R> {
    fn release(self, key_up: Instant) {
        if key_up.duration_since(self.since) < SHORTEST_PRESS {
            std::thread::spawn(move || self.close(Released::TooSoon));
            return;
        }
        let (heard, tail) = channel();
        let _ = self.listener.tail.set(Tail { key_up, heard });
        std::thread::spawn(move || {
            let _ = tail.recv_timeout(LONGEST_TAIL);
            self.close(Released::Spoken);
        });
    }

    fn close(&self, released: Released) {
        self.recording.close();
        let _ = self.listener.sound.send(Sound::Released(released));
    }
}

pub fn listen<M: Microphone>(
    keys: &Receiver<KeyEvent>,
    microphone: &M,
    library: &Library,
    key_down: &AtomicBool,
    jobs: &Sender<Job<M::Recording>>,
) {
    let mut listening: Option<Listening<M::Recording>> = None;
    for KeyEvent { down, at } in keys {
        key_down.store(down, Ordering::SeqCst);
        if !down {
            if let Some(now) = listening.take() {
                now.release(at);
            }
            if jobs.send(Job::KeyUp).is_err() {
                return;
            }
        } else if listening.is_none() {
            let (now, press) = open(microphone, library, at);
            listening = Some(now);
            if jobs.send(Job::Dictate(press)).is_err() {
                return;
            }
        }
    }
    if let Some(now) = listening.take() {
        now.release(Instant::now());
    }
}

fn open<M: Microphone>(
    microphone: &M,
    library: &Library,
    since: Instant,
) -> (Listening<M::Recording>, Press<M::Recording>) {
    let (sound, sounds) = channel();
    let listener = Listener {
        sound,
        tail: Arc::new(OnceLock::new()),
    };
    let recording = microphone
        .record(listener.clone())
        .map_err(|error| listener.fail(error.to_string()))
        .ok();
    let recording = Arc::new(Mutex::new(recording));
    let press = Press {
        settings: library.settings(),
        sounds,
        recording: OpenMicrophone(Arc::clone(&recording)),
    };
    let listening = Listening {
        since,
        listener,
        recording: OpenMicrophone(recording),
    };
    (listening, press)
}
