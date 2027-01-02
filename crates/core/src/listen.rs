use crate::insight;
use crate::keeper::Keeper;
use crate::library::Take;
use crate::platform::{Released, Sound, Tail};
use crate::shortcut::{Gesture, Shortcut};
use crate::{KeyEvent, Library, Listener, Microphone, Result, Settings, Term};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tracing::Span;

const LONGEST_TAIL: Duration = Duration::from_millis(300);

pub enum Job<R> {
    Dictate(Box<Press<R>>),
    KeyUp,
}

pub struct Press<R> {
    pub span: Span,
    pub settings: Settings,
    pub vocabulary: Vec<Term>,
    sounds: Receiver<Sound>,
    lost: Cell<Option<String>>,
    pub take: Option<Take>,
    recording: OpenMicrophone<R>,
}

impl<R> Press<R> {
    pub fn hear(&self) -> Result<(Vec<f32>, Option<Released>)> {
        if let Some(reason) = self.lost.take() {
            return Err(reason.into());
        }
        let mut samples = Vec::new();
        let first = self.sounds.recv()?;
        for sound in std::iter::once(first).chain(self.sounds.try_iter()) {
            match sound {
                Sound::Heard(more) => samples.extend(more),
                Sound::Lost(reason) if samples.is_empty() => return Err(reason.into()),
                Sound::Lost(reason) => {
                    self.lost.set(Some(reason));
                    return Ok((samples, None));
                }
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

    fn is_open(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }
}

struct Listening<R> {
    span: Span,
    listener: Listener,
    recording: OpenMicrophone<R>,
}

impl<R: Send + 'static> Listening<R> {
    fn finish(self, key_up: Instant) {
        let released = Released::Spoken(insight::released_span(&self.span));
        let (heard, tail) = channel();
        let _ = self.listener.tail.set(Tail { key_up, heard });
        std::thread::spawn(move || {
            let _ = tail.recv_timeout(LONGEST_TAIL);
            self.close(released);
        });
    }

    fn cancel(self) {
        std::thread::spawn(move || self.close(Released::TooSoon));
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
    let mut shortcut = Shortcut::new();
    let mut listening: Option<Listening<M::Recording>> = None;
    for event in keys {
        if !listening.as_ref().is_some_and(|now| now.recording.is_open()) {
            shortcut.stop_hands_free();
        }
        let gesture = shortcut.on(event, &library.settings());
        key_down.store(shortcut.key_down(), Ordering::SeqCst);
        match gesture {
            Some(Gesture::Start) => {
                let (now, press) = open(microphone, library);
                listening = Some(now);
                if jobs.send(Job::Dictate(Box::new(press))).is_err() {
                    return;
                }
            }
            Some(Gesture::Finish) => {
                if let Some(now) = listening.take() {
                    now.finish(event.at);
                }
            }
            Some(Gesture::Cancel) => {
                if let Some(now) = listening.take() {
                    now.cancel();
                }
            }
            None => {}
        }
        if !event.down && jobs.send(Job::KeyUp).is_err() {
            return;
        }
    }
    if let Some(now) = listening.take() {
        now.finish(Instant::now());
    }
}

fn open<M: Microphone>(microphone: &M, library: &Library) -> (Listening<M::Recording>, Press<M::Recording>) {
    let span = insight::dictation_span();
    let (sound, heard) = channel();
    let (kept, sounds) = channel();
    let listener = Listener {
        sound,
        tail: Arc::new(OnceLock::new()),
    };
    let kept_on_disk = library
        .start_recording()
        .map_err(|error| tracing::warn!(%error, "the recording is not kept while you speak"))
        .ok();
    let take = kept_on_disk.as_ref().map(|recording| recording.take.clone());
    let recording = Arc::new(Mutex::new(None));
    let closing = OpenMicrophone(Arc::clone(&recording));
    Keeper {
        heard,
        press: kept,
        recording: kept_on_disk,
        span: span.clone(),
        close: move || closing.close(),
    }
    .spawn();
    let opened = microphone
        .record(listener.clone())
        .map_err(|error| listener.fail(error.to_string()))
        .ok();
    *recording.lock().unwrap_or_else(PoisonError::into_inner) = opened;
    let settings = library.settings();
    let press = Press {
        span: span.clone(),
        vocabulary: library.words(&settings),
        settings,
        sounds,
        lost: Cell::new(None),
        take,
        recording: OpenMicrophone(Arc::clone(&recording)),
    };
    let listening = Listening {
        span,
        listener,
        recording: OpenMicrophone(recording),
    };
    (listening, press)
}
