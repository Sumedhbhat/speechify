use crate::insight;
use crate::library::Recording;
use crate::platform::{Released, Sound};
use crate::{Result, SAMPLE_RATE};
use std::sync::mpsc::{Receiver, Sender};
use tracing::Span;

pub const LONGEST: usize = 20 * 60 * SAMPLE_RATE as usize;

pub struct Keeper<C> {
    pub heard: Receiver<Sound>,
    pub press: Sender<Sound>,
    pub recording: Option<Recording>,
    pub span: Span,
    pub close: C,
}

impl<C: FnOnce() + Send + 'static> Keeper<C> {
    pub fn spawn(self) {
        let tracing = tracing::dispatcher::get_default(Clone::clone);
        std::thread::spawn(move || tracing::dispatcher::with_default(&tracing, || self.keep()));
    }

    fn keep(mut self) {
        let mut heard = 0;
        while let Ok(sound) = self.heard.recv() {
            let mut samples = match sound {
                Sound::Heard(samples) => samples,
                ended => {
                    self.stop();
                    let _ = self.press.send(ended);
                    return;
                }
            };
            samples.truncate(LONGEST - heard);
            heard += samples.len();
            if let Err(error) = self.write(&samples) {
                tracing::warn!(%error, "the recording is no longer kept while you speak");
                self.recording = None;
            }
            let _ = self.press.send(Sound::Heard(samples));
            if heard == LONGEST {
                self.cap();
                return;
            }
        }
    }

    fn write(&mut self, samples: &[f32]) -> Result<()> {
        match &mut self.recording {
            Some(recording) => recording.append(samples),
            None => Ok(()),
        }
    }

    fn stop(&mut self) {
        drop(self.recording.take());
    }

    fn cap(mut self) {
        tracing::warn!("the recording reached 20 minutes and was stopped");
        self.stop();
        (self.close)();
        let released = insight::released_span(&self.span);
        let _ = self.press.send(Sound::Released(Released::Spoken(released)));
    }
}
